//! Login autostart through the current user's `Run` registry key.

use std::io;
use std::path::PathBuf;

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};

use super::Autostart;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "LoFloccus";

pub struct RunKey {
    key: String,
    exe: PathBuf,
}

impl RunKey {
    pub fn current_user(exe: PathBuf) -> Self {
        Self {
            key: RUN_KEY.to_owned(),
            exe,
        }
    }

    fn command(&self) -> String {
        format!("\"{}\"", self.exe.display())
    }
}

impl Autostart for RunKey {
    /// True only if the entry starts this very program.
    fn is_enabled(&self) -> bool {
        let value: io::Result<String> = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(&self.key)
            .and_then(|key| key.get_value(VALUE_NAME));
        let Ok(value) = value else { return false };
        let program = value
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or(&value);
        program.to_lowercase() == self.exe.display().to_string().to_lowercase()
    }

    fn set(&self, enabled: bool) -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if enabled {
            let (key, _) = hkcu.create_subkey(&self.key)?;
            return key.set_value(VALUE_NAME, &self.command());
        }
        let removed = hkcu
            .open_subkey_with_flags(&self.key, KEY_SET_VALUE)
            .and_then(|key| key.delete_value(VALUE_NAME));
        match removed {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses a key of its own, never the real `Run` key.
    #[test]
    fn writes_reads_and_removes_the_entry() {
        let scratch = format!(r"Software\LoFloccus-test-{}", std::process::id());
        let entry = |exe: &str| RunKey {
            key: format!(r"{scratch}\Run"),
            exe: PathBuf::from(exe),
        };
        let this = entry(r"C:\Apps With Spaces\LoFloccus.exe");

        assert!(!this.is_enabled());
        this.set(false).unwrap();
        this.set(true).unwrap();
        assert!(this.is_enabled());
        assert!(entry(r"c:\apps with spaces\lofloccus.EXE").is_enabled());
        assert!(!entry(r"C:\Elsewhere\LoFloccus.exe").is_enabled());

        let stored: String = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(&this.key)
            .unwrap()
            .get_value(VALUE_NAME)
            .unwrap();
        assert_eq!(stored, r#""C:\Apps With Spaces\LoFloccus.exe""#);

        this.set(false).unwrap();
        assert!(!this.is_enabled());
        RegKey::predef(HKEY_CURRENT_USER)
            .delete_subkey_all(&scratch)
            .unwrap();
    }
}
