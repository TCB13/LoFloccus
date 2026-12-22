//! Startup and the window's life: close and minimise to tray, restore, quit.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, ViewportCommand};
use lofloccus::VERSION;
use lofloccus::controller::Controller;
use lofloccus::platform;
use lofloccus::server::StartError;
use lofloccus::ui::{self, Action, Update, ViewModel};
use lofloccus::update::{self, InstallError, Updater};

use crate::tray::{Command, Tray};

/// The icon, for the window, its logo and the tray.
const ICON: &[u8] = include_bytes!("../assets/icon-256.png");
/// macOS shows the window icon in the Dock, where icons keep a margin.
#[cfg(target_os = "macos")]
const WINDOW_ICON: &[u8] = include_bytes!("../assets/icon-macos.png");
#[cfg(not(target_os = "macos"))]
const WINDOW_ICON: &[u8] = ICON;

const BACKGROUND_MESSAGE: &str =
    "LoFloccus is running in the background. Click the menu for more options.";

/// Given to the copy started after an update, so that its window is as this
/// one's was, whatever "Start minimized" says.
const SHOWN: &str = "--shown";
const HIDDEN: &str = "--hidden";

/// From the threads that look for and install updates.
enum UpdateEvent {
    /// The version of a newer release.
    Found(String),
    Installed(Result<(), InstallError>),
}

/// Shown before a new copy gives up and closes.
fn port_taken(port: u16) -> String {
    format!(
        "Port {port} is already in use, most likely because LoFloccus is already running.\n\n\
         This copy will now close."
    )
}

/// A warning box titled LoFloccus.
fn warning_box(message: &str) -> rfd::MessageDialog {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("LoFloccus")
        .set_description(message)
}

/// Shows a warning when there is no window.
pub fn alert(message: &str) {
    warning_box(message).show();
}

/// Shows a warning over the window, on a thread of its own. Opened from inside
/// the window's event handler, Windows does not draw the box until something
/// else interrupts: pending repaints never let that thread become idle.
fn alert_over(frame: &eframe::Frame, message: &str) {
    let dialog = warning_box(message).set_parent(frame);
    std::thread::spawn(move || dialog.show());
}

pub fn run() -> Result<(), String> {
    let exe = program_path()?;
    let home = dirs::home_dir().ok_or("Could not find your home folder.")?;
    let local = platform::local_settings_file().ok_or("Could not find the settings folder.")?;
    let locations = platform::locations(&exe, local);
    let (mut controller, warning) = Controller::new(
        locations,
        &platform::default_sync_folder(&home),
        platform::system_autostart(exe.clone()),
    )
    .map_err(|error| error.to_string())?;
    let mut messages: Vec<String> = warning.into_iter().collect();
    match controller.start_server() {
        Ok(()) => {}
        // Most likely a second copy. Say so, and close this one.
        Err(StartError::InUse(port)) => {
            alert(&port_taken(port));
            return Ok(());
        }
        Err(error) => messages.push(error.to_string()),
    }
    let asked = std::env::args_os().nth(1);
    let start_minimized = match asked.as_deref().and_then(OsStr::to_str) {
        Some(SHOWN) => false,
        Some(HIDDEN) => true,
        _ => controller.start_minimized(),
    };
    // A problem is shown at once, so the window is not kept out of sight.
    let start_minimized = start_minimized && messages.is_empty();

    let icon = image::load_from_memory(WINDOW_ICON)
        .map_err(|error| error.to_string())?
        .into_rgba8();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("LoFloccus - v{VERSION}"))
        // Matches the `.desktop` file, which is how Wayland finds the icon.
        .with_app_id("lofloccus")
        .with_inner_size(ui::WINDOW_SIZE)
        .with_resizable(false)
        .with_maximize_button(false)
        .with_icon(egui::IconData {
            width: icon.width(),
            height: icon.height(),
            rgba: icon.into_raw(),
        });
    if start_minimized {
        // Do not steal the focus when starting at login.
        viewport = viewport.with_active(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "LoFloccus",
        options,
        Box::new(move |cc| {
            let updater = Updater::new(exe);
            let app = App::new(cc, controller, updater, start_minimized, messages)?;
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| format!("Could not open the window: {error}"))
}

fn program_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    // Resolve symlinks, except on Windows, where this would give a `\\?\` path.
    if cfg!(windows) {
        Ok(exe)
    } else {
        Ok(exe.canonicalize().unwrap_or(exe))
    }
}

/// The application icon as square RGBA of the given size.
fn icon_rgba(size: u32) -> Result<(Vec<u8>, u32), String> {
    let image = image::load_from_memory(ICON).map_err(|error| error.to_string())?;
    let image = image.resize_exact(size, size, image::imageops::FilterType::Lanczos3);
    Ok((image.into_rgba8().into_raw(), size))
}

/// The size the tray draws at, so that it has nothing left to scale.
#[cfg(windows)]
fn tray_icon_size() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};

    // SAFETY: a getter without pointers or side effects.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    u32::try_from(size).unwrap_or(0).max(16)
}

/// Large enough for high-density screens; the tray scales it down.
#[cfg(not(windows))]
fn tray_icon_size() -> u32 {
    64
}

struct App {
    controller: Controller,
    view: ViewModel,
    logo: ui::Logo,
    tray: Option<Tray>,
    commands: Receiver<Command>,
    updater: Updater,
    update_sender: Sender<UpdateEvent>,
    update_events: Receiver<UpdateEvent>,
    /// The newer release there is to install.
    newer: Option<String>,
    installing: bool,
    /// The window is in the tray.
    hidden: bool,
    was_minimized: bool,
    quitting: bool,
    /// Passes of `logic` so far, counted only until startup is over.
    passes: u8,
    /// Keep the window out of sight once it is up.
    start_minimized: bool,
    /// Messages waiting until the window has settled.
    messages: Vec<String>,
    /// The window, kept invisible while it starts minimised or in the tray.
    #[cfg(windows)]
    cloaked: Option<isize>,
}

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        controller: Controller,
        updater: Updater,
        start_minimized: bool,
        messages: Vec<String>,
    ) -> Result<Self, String> {
        ui::install(&cc.egui_ctx);

        let logo = ui::Logo::new(ICON).map_err(|error| error.to_string())?;

        let (sender, commands) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        let (icon, size) = icon_rgba(tray_icon_size())?;
        let tray = Tray::new(icon, size, move |command| {
            let _ = sender.send(command);
            ctx.request_repaint();
        });
        // Without a tray the window behaves as an ordinary one.
        let tray = tray
            .inspect_err(|error| eprintln!("No tray icon: {error}"))
            .ok();

        #[cfg(windows)]
        let cloaked = {
            let window = window_handle(cc).filter(|_| start_minimized);
            if let Some(window) = window {
                set_cloaked(window, true);
            }
            window
        };

        let (update_sender, update_events) = mpsc::channel();

        let app = Self {
            view: controller.view(),
            controller,
            updater,
            update_sender,
            update_events,
            newer: None,
            installing: false,
            logo,
            tray,
            commands,
            hidden: false,
            was_minimized: false,
            quitting: false,
            passes: 0,
            start_minimized,
            messages,
            #[cfg(windows)]
            cloaked,
        };
        if app.controller.check_updates() {
            app.check_for_updates(&cc.egui_ctx);
        }
        Ok(app)
    }

    /// Looks for a newer release, without holding anything up.
    fn check_for_updates(&self, ctx: &egui::Context) {
        let (updater, sender, ctx) = (
            self.updater.clone(),
            self.update_sender.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || match updater.check() {
            Ok(Some(version)) => {
                let _ = sender.send(UpdateEvent::Found(version));
                ctx.request_repaint();
            }
            Ok(None) => {}
            // Being offline is no reason to bother anyone.
            Err(error) => eprintln!("Could not check for updates: {error}"),
        });
    }

    /// Downloads and installs the newer release, if there is one.
    fn start_update(&mut self, ctx: &egui::Context) -> bool {
        let Some(version) = self.newer.clone().filter(|_| !self.installing) else {
            return false;
        };
        self.installing = true;
        self.refresh_view();
        ctx.request_repaint();
        let (updater, sender, ctx) = (
            self.updater.clone(),
            self.update_sender.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || {
            let result = updater.install(&version);
            let _ = sender.send(UpdateEvent::Installed(result));
            ctx.request_repaint();
        });
        true
    }

    fn refresh_view(&mut self) {
        self.view = self.controller.view();
        self.view.update = match (&self.newer, self.installing) {
            (_, true) => Update::Installing,
            (Some(_), false) => Update::Available,
            (None, false) => Update::None,
        };
    }

    fn handle_update_events(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        while let Ok(event) = self.update_events.try_recv() {
            match event {
                // The box may have been unticked while the answer was coming.
                UpdateEvent::Found(version) if self.controller.check_updates() => {
                    if let Some(tray) = &self.tray {
                        tray.notify_update(&version);
                    }
                    self.newer = Some(version);
                    self.refresh_view();
                    ctx.request_repaint();
                }
                UpdateEvent::Found(_) => {}
                UpdateEvent::Installed(Ok(())) => self.restart(ctx, frame),
                UpdateEvent::Installed(Err(error)) => {
                    self.installing = false;
                    self.restore(ctx);
                    alert_over(frame, &error.to_string());
                    if matches!(error, InstallError::CannotReplace(_)) {
                        platform::open_url(update::DOWNLOAD_PAGE);
                    }
                }
            }
        }
    }

    /// Starts the newly installed program in place of this one.
    fn restart(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let minimized = ctx.input(|input| input.viewport().minimized == Some(true));
        let window = if self.hidden || minimized {
            HIDDEN
        } else {
            SHOWN
        };
        // The new copy needs the port.
        self.controller.stop_server();
        let started = std::process::Command::new(&self.updater.program)
            .arg(window)
            .spawn();
        match started {
            Ok(_) => self.quit(ctx),
            Err(error) => {
                if let Err(error) = self.controller.start_server() {
                    eprintln!("{error}");
                }
                self.installing = false;
                self.newer = None;
                self.restore(ctx);
                alert_over(
                    frame,
                    &format!(
                        "The update is installed, but LoFloccus could not be restarted: {error}\n\n\
                         It will be used the next time LoFloccus starts."
                    ),
                );
            }
        }
    }

    fn quit(&mut self, ctx: &egui::Context) {
        self.quitting = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
        ctx.request_repaint();
    }

    fn tray_mode(&self) -> bool {
        self.tray.is_some() && self.controller.hide_to_tray()
    }

    fn hide(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        set_dock_icon(false);
        if let Some(tray) = &self.tray {
            tray.notify("LoFloccus", BACKGROUND_MESSAGE);
        }
    }

    fn restore(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        // The minimised state is still reported for a moment; do not hide again.
        self.was_minimized = true;
        self.uncloak();
        set_dock_icon(true);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        // Network addresses may have changed meanwhile.
        self.refresh_view();
        ctx.request_repaint();
    }

    fn uncloak(&mut self) {
        #[cfg(windows)]
        if let Some(window) = self.cloaked.take() {
            set_cloaked(window, false);
        }
    }

    /// Applies "Start minimized". `eframe` shows the window after its first
    /// frame and then runs the commands sent during it.
    fn start_up(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        match self.passes {
            0 => {
                if self.start_minimized {
                    if self.tray_mode() {
                        self.hide(ctx);
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                }
                ctx.request_repaint();
            }
            1 => {
                self.uncloak();
                ctx.request_repaint();
            }
            _ => {
                if !self.messages.is_empty() {
                    alert_over(frame, &std::mem::take(&mut self.messages).join("\n\n"));
                }
            }
        }
        self.passes = self.passes.saturating_add(1);
    }

    fn change_folder(&mut self, frame: &eframe::Frame) -> Result<(), String> {
        let picked = rfd::FileDialog::new()
            .set_title("Pick a Directory")
            .set_directory(platform::native_path(&self.controller.sync_folder()))
            .set_parent(frame)
            .pick_folder();
        match picked {
            Some(folder) => self.controller.set_sync_folder(&folder),
            None => Ok(()),
        }
    }
}

impl eframe::App for App {
    /// Runs for every frame, and while the window is hidden whenever a repaint
    /// is requested.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Open => self.restore(ctx),
                Command::Quit => self.quit(ctx),
                Command::Update => {
                    // The window may be out of sight, so say that it began.
                    if self.start_update(ctx)
                        && let (Some(tray), Some(version)) = (&self.tray, &self.newer)
                    {
                        let message = format!("Downloading LoFloccus {version}...");
                        tray.notify("LoFloccus", &message);
                    }
                }
            }
        }

        let (close_requested, minimized) = ctx.input(|input| {
            let viewport = input.viewport();
            (viewport.close_requested(), viewport.minimized == Some(true))
        });
        if close_requested && !self.quitting && self.tray_mode() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide(ctx);
        }
        if minimized && !self.was_minimized && !self.hidden && self.passes > 1 && self.tray_mode() {
            self.hide(ctx);
        }
        self.was_minimized = minimized;

        self.start_up(ctx, frame);
        // After start-up, so that the notification about an update is not
        // covered by the one about running in the background.
        self.handle_update_events(ctx, frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let logo = self.logo.texture(ui.ctx());
        let actions = ui::show(ui, &self.view, Some(logo));
        if actions.is_empty() {
            return;
        }
        for action in actions {
            let result = match action {
                Action::ChangeFolder => self.change_folder(frame),
                Action::UpdateNow => {
                    self.start_update(ui.ctx());
                    Ok(())
                }
                other => self.controller.apply(other),
            };
            if let Err(message) = result {
                alert_over(frame, &message);
            }
            if let Action::CheckUpdates(_) = action {
                if self.controller.check_updates() {
                    self.check_for_updates(ui.ctx());
                } else {
                    self.newer = None;
                }
            }
        }
        self.refresh_view();
        ui.ctx().request_repaint();
    }

    fn on_exit(&mut self) {
        self.controller.stop_server();
    }
}

#[cfg(windows)]
fn window_handle(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};

    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// A cloaked window is "shown" to the program but not drawn on screen.
#[cfg(windows)]
fn set_cloaked(window: isize, cloaked: bool) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};

    let value = i32::from(cloaked);
    // SAFETY: `window` is our own live window, and `value` is the `BOOL` the
    // attribute takes, valid for the duration of the call.
    unsafe {
        DwmSetWindowAttribute(
            window as _,
            DWMWA_CLOAK as u32,
            (&raw const value).cast(),
            size_of::<i32>() as u32,
        );
    }
}

/// On macOS the Dock icon disappears while the app is in the tray.
#[cfg(target_os = "macos")]
fn set_dock_icon(visible: bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    if let Some(main_thread) = MainThreadMarker::new() {
        let policy = if visible {
            NSApplicationActivationPolicy::Regular
        } else {
            NSApplicationActivationPolicy::Accessory
        };
        NSApplication::sharedApplication(main_thread).setActivationPolicy(policy);
    }
}

#[cfg(not(target_os = "macos"))]
fn set_dock_icon(_visible: bool) {}
