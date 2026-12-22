//! The tray icon, its menu and its notifications.

use std::error::Error;
use std::sync::Arc;

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

const OPEN: &str = "open";
const QUIT: &str = "quit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    Quit,
    /// The notification about a newer release was clicked. Never on macOS.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Update,
}

type Handler = Arc<dyn Fn(Command) + Send + Sync>;

pub struct Tray {
    icon: TrayIcon,
    /// Linux reports clicks to the thread that showed the notification.
    #[cfg(not(any(windows, target_os = "macos")))]
    on_command: Handler,
}

impl Tray {
    /// Creates the icon. Must be called on the main thread once the event loop
    /// is running. `icon` is square RGBA.
    pub fn new(
        rgba: Vec<u8>,
        size: u32,
        on_command: impl Fn(Command) + Send + Sync + 'static,
    ) -> Result<Self, Box<dyn Error>> {
        let on_command: Handler = Arc::new(on_command);
        let menu_command = Arc::clone(&on_command);
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            match event.id().as_ref() {
                OPEN => menu_command(Command::Open),
                QUIT => menu_command(Command::Quit),
                _ => {}
            }
        })));

        let menu = Menu::new();
        menu.append(&MenuItem::with_id(OPEN, "Open LoFloccus", true, None))?;
        menu.append(&MenuItem::with_id(QUIT, "Quit", true, None))?;

        // The menu opens on a left click as well as a right click.
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(true)
            .with_icon(Icon::from_rgba(rgba, size, size)?)
            .build()?;

        #[cfg(windows)]
        balloon::watch(icon.window_handle() as _, on_command);

        Ok(Self {
            icon,
            #[cfg(not(any(windows, target_os = "macos")))]
            on_command,
        })
    }

    /// A balloon from the tray icon, as `QSystemTrayIcon::showMessage` shows.
    #[cfg(windows)]
    pub fn notify(&self, title: &str, message: &str) {
        balloon::offers_update(false);
        self.balloon(title, message);
    }

    /// Says that `version` is out. Clicking this installs it.
    #[cfg(windows)]
    pub fn notify_update(&self, version: &str) {
        self.balloon("LoFloccus", &click_to_update(version));
        balloon::offers_update(true);
    }

    #[cfg(windows)]
    fn balloon(&self, title: &str, message: &str) {
        use windows_sys::Win32::UI::Shell::{
            NIF_INFO, NIIF_USER, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
        };

        fn fill(field: &mut [u16], text: &str) {
            // The last element stays zero.
            let room = field.len() - 1;
            for (slot, unit) in field.iter_mut().take(room).zip(text.encode_utf16()) {
                *slot = unit;
            }
        }

        // SAFETY: the structure is plain data, and all zeroes is valid for it.
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.icon.window_handle() as _;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_USER;
        fill(&mut data.szInfoTitle, title);
        fill(&mut data.szInfo, message);

        // `tray-icon` does not expose the icon's numeric ID. Its window owns
        // exactly one icon, so the only ID the shell accepts is the right one.
        let shown = (1..=32).any(|id| {
            data.uID = id;
            // SAFETY: `data` is initialised and lives across the call.
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) != 0 }
        });
        if !shown {
            eprintln!("Could not show the tray notification.");
        }
    }

    #[cfg(not(windows))]
    pub fn notify(&self, title: &str, message: &str) {
        let _ = &self.icon;
        let (title, message) = (title.to_owned(), message.to_owned());
        // The notification service can be slow to answer.
        std::thread::spawn(move || {
            let shown = notify_rust::Notification::new()
                .summary(&title)
                .body(&message)
                .show();
            if let Err(error) = shown {
                eprintln!("Could not show a notification: {error}");
            }
        });
    }

    /// Says that `version` is out. It is installed from the window.
    #[cfg(target_os = "macos")]
    pub fn notify_update(&self, version: &str) {
        let message = format!("LoFloccus {version} is available. Open LoFloccus to update.");
        self.notify("LoFloccus", &message);
    }

    /// Says that `version` is out. Clicking this installs it.
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn notify_update(&self, version: &str) {
        let message = click_to_update(version);
        let on_command = Arc::clone(&self.on_command);
        std::thread::spawn(move || {
            let shown = notify_rust::Notification::new()
                .summary("LoFloccus")
                .body(&message)
                // "default" is a click on the notification itself.
                .action("default", "Update Now")
                .show();
            match shown {
                // Returns once the notification is clicked or closed.
                Ok(notification) => notification.wait_for_action(|action| {
                    if action == "default" {
                        on_command(Command::Update);
                    }
                }),
                Err(error) => eprintln!("Could not show a notification: {error}"),
            }
        });
    }
}

#[cfg(not(target_os = "macos"))]
fn click_to_update(version: &str) -> String {
    format!("LoFloccus {version} is available. Click here to update.")
}

/// Clicks on balloons, which `tray-icon` does not report. They arrive as
/// messages to the window that owns the icon, so that window is listened to.
#[cfg(windows)]
mod balloon {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{
        DefSubclassProc, NIN_BALLOONUSERCLICK, RemoveWindowSubclass, SetWindowSubclass,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_NCDESTROY, WM_USER};

    use super::{Command, Handler};

    /// Marks our subclass of the window.
    const ID: usize = 1;

    /// The balloon last shown is the one about an update.
    static OFFERS_UPDATE: AtomicBool = AtomicBool::new(false);
    static HANDLER: OnceLock<Handler> = OnceLock::new();

    pub fn offers_update(yes: bool) {
        OFFERS_UPDATE.store(yes, Ordering::Relaxed);
    }

    /// `window` must belong to the calling thread. Only the first handler
    /// is kept: there is one tray icon.
    pub fn watch(window: HWND, on_command: Handler) {
        let _ = HANDLER.set(on_command);
        // SAFETY: `listen` has the signature of a subclass procedure and takes
        // no data; it removes itself when the window goes.
        if unsafe { SetWindowSubclass(window, Some(listen), ID, 0) } == 0 {
            eprintln!("Clicks on tray notifications will not be seen.");
        }
    }

    unsafe extern "system" fn listen(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _data: usize,
    ) -> LRESULT {
        // The icon's message number is private to `tray-icon`, but it is one of
        // the window's own, and carries the event in `lparam`.
        if message >= WM_USER
            && lparam as u32 == NIN_BALLOONUSERCLICK
            && OFFERS_UPDATE.swap(false, Ordering::Relaxed)
            && let Some(on_command) = HANDLER.get()
        {
            on_command(Command::Update);
        }
        if message == WM_NCDESTROY {
            // SAFETY: removes the procedure that is running, as documented.
            unsafe { RemoveWindowSubclass(window, Some(listen), id) };
        }
        // SAFETY: passes on exactly what was received.
        unsafe { DefSubclassProc(window, message, wparam, lparam) }
    }

    #[cfg(test)]
    mod tests {
        use std::sync::Arc;
        use std::sync::mpsc;

        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, SendMessageW, WM_LBUTTONUP,
        };

        use super::*;

        #[test]
        fn only_a_click_on_the_update_balloon_is_reported() {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // A window that is never on screen.
            // SAFETY: a built-in class, and no pointers beyond its name.
            let window = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!window.is_null());
            let (sender, commands) = mpsc::channel();
            watch(
                window,
                Arc::new(move |command| sender.send(command).unwrap()),
            );
            let send = |event: u32| {
                // SAFETY: our own window, on this thread.
                unsafe { SendMessageW(window, WM_USER + 100, 1, event as LPARAM) };
                commands.try_iter().collect::<Vec<_>>()
            };

            assert_eq!(send(NIN_BALLOONUSERCLICK), [], "some other balloon");
            offers_update(true);
            assert_eq!(send(WM_LBUTTONUP), [], "a click on the icon");
            assert_eq!(send(NIN_BALLOONUSERCLICK), [Command::Update]);
            assert_eq!(send(NIN_BALLOONUSERCLICK), [], "a second click");

            // SAFETY: as above.
            unsafe { DestroyWindow(window) };
        }
    }
}
