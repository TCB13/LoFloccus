//! The tray icon, its menu and its notification.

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
}

pub struct Tray {
    icon: TrayIcon,
}

impl Tray {
    /// Creates the icon. Must be called on the main thread once the event loop
    /// is running. `icon` is square RGBA.
    pub fn new(
        rgba: Vec<u8>,
        size: u32,
        on_command: impl Fn(Command) + Send + Sync + 'static,
    ) -> Result<Self, Box<dyn Error>> {
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            match event.id().as_ref() {
                OPEN => on_command(Command::Open),
                QUIT => on_command(Command::Quit),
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
        Ok(Self { icon })
    }

    /// A balloon from the tray icon, as `QSystemTrayIcon::showMessage` shows.
    #[cfg(windows)]
    pub fn notify(&self, title: &str, message: &str) {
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
}
