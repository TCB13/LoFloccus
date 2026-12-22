//! What the window and tray actions do. Errors come back as messages to show.

use std::io;
use std::path::{Path, PathBuf};

use crate::netinfo;
use crate::platform::{self, Autostart};
use crate::server::{Config, Server, StartError};
use crate::settings::{self, Defaults, Locations, Store};
use crate::ui::{Action, Update, ViewModel};

const AUTOSTART_FAILED: &str =
    "Could not update login autostart. Please check permissions and try again.";

pub struct Controller {
    store: Store,
    autostart: Box<dyn Autostart>,
    /// Synced until another folder is chosen, and created when needed.
    default_folder: String,
    server: Option<Server>,
}

impl Controller {
    /// Loads the settings. The second value is a warning to show the user.
    pub fn new(
        locations: Locations,
        default_folder: &Path,
        autostart: Box<dyn Autostart>,
    ) -> io::Result<(Self, Option<String>)> {
        let default_folder = platform::stored_path(default_folder);
        let defaults = Defaults::random(default_folder.clone(), autostart.is_enabled());
        let (store, failure) = Store::open(locations, &defaults)?;
        let warning = failure.map(|error| {
            format!(
                "Could not save settings to {}: {error}",
                store.path().display()
            )
        });

        // Rewritten at each start, in case the program has moved.
        if store.get_bool(settings::START_AT_LOGIN)
            && let Err(error) = autostart.set(true)
        {
            eprintln!("Could not update login autostart: {error}");
        }

        let controller = Self {
            store,
            autostart,
            default_folder,
            server: None,
        };
        Ok((controller, warning))
    }

    pub fn server_config(&self) -> Config {
        let mut path = self.store.get(settings::SERVER_PATH);
        if path.is_empty() {
            path = self.default_folder.clone();
        }
        Config {
            address: self.store.get(settings::SERVER_ADDR),
            port: self.store.get(settings::SERVER_PORT),
            root: PathBuf::from(path),
            user: self.store.get(settings::SERVER_USER),
            password: self.store.get(settings::SERVER_PASSWD),
        }
    }

    pub fn server(&self) -> Option<&Server> {
        self.server.as_ref()
    }

    pub fn start_server(&mut self) -> Result<(), StartError> {
        self.stop_server();
        let config = self.server_config();
        // Only our own folder is created: a chosen one that is missing may be
        // on a drive that is not plugged in.
        if config.root == Path::new(&self.default_folder) {
            std::fs::create_dir_all(&config.root)
                .map_err(|error| StartError::Folder(config.root.clone(), error))?;
        }
        self.server = Some(Server::start(config)?);
        Ok(())
    }

    /// Starts again after a change, with a failure as a message to show.
    fn restart_server(&mut self) -> Result<(), String> {
        self.start_server().map_err(|error| error.to_string())
    }

    pub fn stop_server(&mut self) {
        // Dropping the server stops it and frees the port.
        self.server = None;
    }

    pub fn start_minimized(&self) -> bool {
        self.store.get_bool(settings::START_MINIMIZED)
    }

    pub fn hide_to_tray(&self) -> bool {
        self.store.get_bool(settings::HIDE_TO_TRAY)
    }

    pub fn check_updates(&self) -> bool {
        self.store.get_bool(settings::CHECK_UPDATES)
    }

    pub fn sync_folder(&self) -> String {
        self.store.get(settings::SERVER_PATH)
    }

    pub fn view(&self) -> ViewModel {
        let store = &self.store;
        let shared_network = store.get_bool(settings::SHARED_NETWORK);
        let others = if shared_network {
            netinfo::lan_ipv4()
        } else {
            Vec::new()
        };
        let (server_text, server_tooltip) =
            netinfo::server_labels(&store.get(settings::SERVER_PORT), &others);

        let mut sync_path = store.get(settings::SERVER_PATH);
        if cfg!(not(windows))
            && let Some(home) = dirs::home_dir()
        {
            sync_path = platform::abbreviate_home(&sync_path, &home.to_string_lossy());
        }

        ViewModel {
            sync_path,
            server_text,
            server_tooltip,
            username: store.get(settings::SERVER_USER),
            password: store.get(settings::SERVER_PASSWD),
            start_minimized: self.start_minimized(),
            start_at_login: store.get_bool(settings::START_AT_LOGIN),
            hide_to_tray: self.hide_to_tray(),
            shared_network,
            portable: store.is_portable(),
            portable_available: store.portable_available(),
            check_updates: self.check_updates(),
            // The app fills this in: it does the checking.
            update: Update::None,
        }
    }

    /// Carries out a window action. `ChangeFolder` is not handled here because
    /// it needs a dialog first: see [`Self::set_sync_folder`]. Nor is
    /// `UpdateNow`, which is the app's to carry out.
    pub fn apply(&mut self, action: Action) -> Result<(), String> {
        match action {
            Action::ChangeFolder | Action::UpdateNow => Ok(()),
            Action::CheckUpdates(on) => self.save(settings::CHECK_UPDATES, on),
            Action::StartMinimized(on) => self.save(settings::START_MINIMIZED, on),
            Action::HideToTray(on) => self.save(settings::HIDE_TO_TRAY, on),
            Action::StartAtLogin(on) => self.set_start_at_login(on),
            Action::SharedNetwork(on) => self.set_shared_network(on),
            Action::Portable(on) => self
                .store
                .set_portable(on)
                .map_err(|error| format!("Could not change portable mode: {error}")),
        }
    }

    pub fn set_sync_folder(&mut self, folder: &Path) -> Result<(), String> {
        self.store
            .set(settings::SERVER_PATH, &platform::stored_path(folder))
            .map_err(save_failed)?;
        self.restart_server()
    }

    fn save(&mut self, key: &str, value: bool) -> Result<(), String> {
        self.store.set_bool(key, value).map_err(save_failed)
    }

    fn set_start_at_login(&mut self, on: bool) -> Result<(), String> {
        if self.autostart.set(on).is_err() {
            let actual = self.autostart.is_enabled();
            self.save(settings::START_AT_LOGIN, actual)?;
            return Err(AUTOSTART_FAILED.to_owned());
        }
        self.save(settings::START_AT_LOGIN, on)
    }

    fn set_shared_network(&mut self, on: bool) -> Result<(), String> {
        self.save(settings::SHARED_NETWORK, on)?;
        self.store
            .set(
                settings::SERVER_ADDR,
                if on { "0.0.0.0" } else { "127.0.0.1" },
            )
            .map_err(save_failed)?;
        self.restart_server()
    }
}

fn save_failed(error: io::Error) -> String {
    format!("Could not save settings: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[derive(Default, Clone)]
    struct FakeAutostart {
        enabled: Rc<Cell<bool>>,
        broken: Rc<Cell<bool>>,
        writes: Rc<Cell<u32>>,
    }

    impl Autostart for FakeAutostart {
        fn is_enabled(&self) -> bool {
            self.enabled.get()
        }

        fn set(&self, enabled: bool) -> io::Result<()> {
            if self.broken.get() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            self.writes.set(self.writes.get() + 1);
            self.enabled.set(enabled);
            Ok(())
        }
    }

    fn controller(root: &Path, autostart: &FakeAutostart) -> Controller {
        let locations = Locations {
            local: root.join("settings.ini"),
            portable: Some(root.join("app").join(settings::PORTABLE_FILE_NAME)),
        };
        let (controller, warning) = Controller::new(
            locations,
            &root.join("Storage"),
            Box::new(autostart.clone()),
        )
        .unwrap();
        assert_eq!(warning, None);
        controller
    }

    #[test]
    fn a_new_installation_syncs_its_own_folder_and_creates_it() {
        let root = tempfile::tempdir().unwrap();
        let storage = root.path().join("home").join("Storage");
        let locations = Locations {
            local: root.path().join("settings.ini"),
            portable: None,
        };
        let autostart = Box::new(FakeAutostart::default());
        let (mut controller, _) = Controller::new(locations, &storage, autostart).unwrap();
        assert_eq!(controller.sync_folder(), platform::stored_path(&storage));
        assert!(!storage.exists());

        controller.start_server().unwrap();
        assert!(storage.is_dir());
    }

    #[test]
    fn a_missing_chosen_folder_is_not_created() {
        let root = tempfile::tempdir().unwrap();
        let mut controller = controller(root.path(), &FakeAutostart::default());
        let chosen = root.path().join("unplugged");
        controller.set_sync_folder(&chosen).unwrap();
        assert!(!chosen.exists());
    }

    #[test]
    fn autostart_follows_the_checkbox() {
        let root = tempfile::tempdir().unwrap();
        let autostart = FakeAutostart::default();
        let mut first = controller(root.path(), &autostart);
        assert!(!first.view().start_at_login);
        assert_eq!(autostart.writes.get(), 0);

        first.apply(Action::StartAtLogin(true)).unwrap();
        assert!(autostart.enabled.get() && first.view().start_at_login);

        // The entry is written again at the next start.
        controller(root.path(), &autostart);
        assert_eq!(autostart.writes.get(), 2);
    }

    #[test]
    fn an_existing_entry_ticks_the_box_on_first_run() {
        let root = tempfile::tempdir().unwrap();
        let autostart = FakeAutostart::default();
        autostart.enabled.set(true);
        assert!(controller(root.path(), &autostart).view().start_at_login);
    }

    #[test]
    fn a_failed_autostart_change_restores_the_box() {
        let root = tempfile::tempdir().unwrap();
        let autostart = FakeAutostart::default();
        let mut controller = controller(root.path(), &autostart);
        autostart.broken.set(true);
        assert_eq!(
            controller.apply(Action::StartAtLogin(true)),
            Err(AUTOSTART_FAILED.to_owned())
        );
        assert!(!controller.view().start_at_login);
    }

    #[test]
    fn checkboxes_are_remembered() {
        let root = tempfile::tempdir().unwrap();
        let autostart = FakeAutostart::default();
        let mut first = controller(root.path(), &autostart);
        first.apply(Action::StartMinimized(true)).unwrap();
        first.apply(Action::HideToTray(true)).unwrap();
        first.apply(Action::Portable(true)).unwrap();

        let view = controller(root.path(), &autostart).view();
        assert!(view.start_minimized && view.hide_to_tray && view.portable);
    }

    #[test]
    fn update_checks_are_on_until_turned_off() {
        let root = tempfile::tempdir().unwrap();
        let autostart = FakeAutostart::default();
        let mut first = controller(root.path(), &autostart);
        assert!(first.view().check_updates);
        first.apply(Action::CheckUpdates(false)).unwrap();
        assert!(!controller(root.path(), &autostart).view().check_updates);
    }

    #[test]
    fn sharing_changes_the_bind_address() {
        let root = tempfile::tempdir().unwrap();
        let autostart = FakeAutostart::default();
        let mut controller = controller(root.path(), &autostart);
        // Any free port, so the test cannot collide with a running copy.
        controller.store.set(settings::SERVER_PORT, "0").unwrap();
        controller.start_server().unwrap();
        assert!(controller.server().unwrap().address().ip().is_loopback());
        assert_eq!(controller.server_config().address, "127.0.0.1");

        // Binding 0.0.0.0 can raise a firewall prompt, so only the setting is
        // checked here.
        controller.stop_server();
        controller.save(settings::SHARED_NETWORK, true).unwrap();
        assert!(controller.view().shared_network);
    }

    #[test]
    fn a_new_folder_is_stored_and_served() {
        let root = tempfile::tempdir().unwrap();
        let autostart = FakeAutostart::default();
        let mut controller = controller(root.path(), &autostart);
        controller.store.set(settings::SERVER_PORT, "0").unwrap();

        let folder = root.path().join("Bookmarks");
        controller.set_sync_folder(&folder).unwrap();
        assert_eq!(controller.sync_folder(), platform::stored_path(&folder));
        assert_eq!(controller.server_config().root, folder);
        assert!(controller.server().is_some());
    }

    #[test]
    fn a_bad_port_is_reported() {
        let root = tempfile::tempdir().unwrap();
        let mut controller = controller(root.path(), &FakeAutostart::default());
        controller.store.set(settings::SERVER_PORT, "http").unwrap();
        let message = controller.start_server().unwrap_err().to_string();
        assert!(message.contains("'http'"), "{message}");
        assert!(controller.server().is_none());
    }
}
