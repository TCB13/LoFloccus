//! Login autostart through an XDG autostart `.desktop` file.

use std::io;
use std::path::{Path, PathBuf};

use super::Autostart;

const FILE_NAME: &str = "LoFloccus.desktop";

pub struct DesktopEntry {
    file: PathBuf,
    exe: PathBuf,
}

impl DesktopEntry {
    pub fn current_user(exe: PathBuf) -> Self {
        let config = dirs::config_dir().unwrap_or_default();
        Self {
            file: config.join("autostart").join(FILE_NAME),
            exe,
        }
    }
}

impl Autostart for DesktopEntry {
    fn is_enabled(&self) -> bool {
        self.file.is_file()
    }

    fn set(&self, enabled: bool) -> io::Result<()> {
        if enabled {
            super::write_file(&self.file, &desktop_entry(&self.exe))
        } else {
            super::remove_if_present(&self.file)
        }
    }
}

pub fn desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=LoFloccus\n\
         Exec={}\n\
         Icon=lofloccus\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n",
        exec_argument(&exe.to_string_lossy())
    )
}

/// Quotes a program path as the Desktop Entry Specification requires for `Exec`.
fn exec_argument(path: &str) -> String {
    let mut quoted = String::from("\"");
    for c in path.chars() {
        match c {
            // Escaped once for the quoted argument and once for the file format.
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                quoted.push_str(r"\\");
                quoted.push(c);
            }
            // `%` introduces a field code.
            '%' => quoted.push_str("%%"),
            '\n' => quoted.push_str(r"\n"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_the_program_path() {
        assert_eq!(exec_argument("/opt/My Apps/x"), r#""/opt/My Apps/x""#);
        assert_eq!(exec_argument(r"/a$b"), r#""/a\\$b""#);
        assert_eq!(exec_argument(r"/a\b"), r#""/a\\\\b""#);
        assert_eq!(exec_argument("/100%"), r#""/100%%""#);
        assert!(desktop_entry(Path::new("/x")).contains("\nExec=\"/x\"\n"));
    }
}
