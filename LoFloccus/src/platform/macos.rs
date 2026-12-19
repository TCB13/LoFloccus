//! Login autostart through a per-user LaunchAgent.

use std::io;
use std::path::{Path, PathBuf};

use super::Autostart;

const LABEL: &str = "com.lofloccus.app.loginitem";

pub struct LaunchAgent {
    plist: PathBuf,
    exe: PathBuf,
}

impl LaunchAgent {
    pub fn current_user(exe: PathBuf) -> Self {
        let home = dirs::home_dir().unwrap_or_default();
        let plist = home
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{LABEL}.plist"));
        Self { plist, exe }
    }
}

impl Autostart for LaunchAgent {
    fn is_enabled(&self) -> bool {
        self.plist.is_file()
    }

    fn set(&self, enabled: bool) -> io::Result<()> {
        if enabled {
            super::write_file(&self.plist, &property_list(&self.exe))
        } else {
            super::remove_if_present(&self.plist)
        }
    }
}

pub fn property_list(exe: &Path) -> String {
    let exe = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_the_program_path() {
        let text = property_list(Path::new("/Apps/A & <B>/LoFloccus"));
        assert!(text.contains("<string>/Apps/A &amp; &lt;B&gt;/LoFloccus</string>"));
        assert!(text.contains("<string>com.lofloccus.app.loginitem</string>"));
    }

    #[test]
    fn creates_and_removes_the_file() {
        let root = tempfile::tempdir().unwrap();
        let agent = LaunchAgent {
            plist: root.path().join("LaunchAgents").join("a.plist"),
            exe: "/Applications/LoFloccus".into(),
        };
        agent.set(false).unwrap();
        agent.set(true).unwrap();
        assert!(agent.is_enabled());
        agent.set(false).unwrap();
        assert!(!agent.is_enabled());
    }
}
