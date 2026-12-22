//! Settings, stored in the same INI file and format as the Qt app's `QSettings`,
//! so that existing installations keep their port, password and folder.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use rand::RngExt as _;

pub const PORTABLE_FILE_NAME: &str = "lofloccus-settings.ini";

pub const SERVER_ADDR: &str = "serveraddr";
pub const SERVER_PORT: &str = "serverport";
pub const SERVER_PATH: &str = "serverpath";
pub const SERVER_USER: &str = "serveruser";
pub const SERVER_PASSWD: &str = "serverpasswd";
pub const START_AT_LOGIN: &str = "startatlogin";
pub const START_MINIMIZED: &str = "startminimized";
pub const HIDE_TO_TRAY: &str = "hidetosystray";
pub const SHARED_NETWORK: &str = "sharednetwork";
pub const PORTABLE_MODE: &str = "portablemode";
pub const CHECK_UPDATES: &str = "checkupdates";

const GENERAL: &str = "General";

/// An INI file. Values are kept escaped, so that entries this app does not
/// know about are written back exactly as they were read.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Ini {
    sections: BTreeMap<String, BTreeMap<String, String>>,
}

impl Ini {
    pub fn parse(bytes: &[u8]) -> Self {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        // Qt writes ASCII only. Anything else was typed by hand.
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|&byte| char::from(byte)).collect(),
        };

        let mut ini = Self::default();
        let mut section = GENERAL.to_owned();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[') {
                section = name.strip_suffix(']').unwrap_or(name).to_owned();
            } else if let Some((key, value)) = line.split_once('=') {
                ini.sections
                    .entry(section.clone())
                    .or_default()
                    .insert(key.trim().to_owned(), value.trim().to_owned());
            }
        }
        ini
    }

    pub fn serialize(&self) -> String {
        let newline = if cfg!(windows) { "\r\n" } else { "\n" };
        let general = self.sections.get_key_value(GENERAL);
        let others = self.sections.iter().filter(|(name, _)| *name != GENERAL);

        let mut out = String::new();
        for (name, entries) in general.into_iter().chain(others) {
            if !out.is_empty() {
                out.push_str(newline);
            }
            out.push_str(&format!("[{name}]{newline}"));
            for (key, value) in entries {
                out.push_str(&format!("{key}={value}{newline}"));
            }
        }
        out
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.sections
            .get(GENERAL)?
            .get(key)
            .map(|raw| unescape(raw))
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.sections
            .entry(GENERAL.to_owned())
            .or_default()
            .insert(key.to_owned(), escape(value));
    }
}

/// The escaping of `QSettingsPrivate::iniEscapedString` (Qt 5).
fn escape(value: &str) -> String {
    let mut out = String::new();
    if value.starts_with('@') {
        out.push('@');
    }
    let mut needs_quotes = false;
    let mut escape_next_if_hex = false;
    for unit in value.encode_utf16() {
        let ascii = u8::try_from(unit).ok();
        needs_quotes |= matches!(ascii, Some(b';' | b',' | b'='));

        // A hex digit after `\x..` would be read as part of that escape.
        if escape_next_if_hex && ascii.is_some_and(|byte| byte.is_ascii_hexdigit()) {
            out.push_str(&format!("\\x{unit:x}"));
            continue;
        }
        escape_next_if_hex = false;

        match ascii {
            Some(0) => {
                out.push_str("\\0");
                escape_next_if_hex = true;
            }
            Some(0x07) => out.push_str("\\a"),
            Some(0x08) => out.push_str("\\b"),
            Some(0x09) => out.push_str("\\t"),
            Some(0x0a) => out.push_str("\\n"),
            Some(0x0b) => out.push_str("\\v"),
            Some(0x0c) => out.push_str("\\f"),
            Some(0x0d) => out.push_str("\\r"),
            Some(byte @ (b'"' | b'\\')) => {
                out.push('\\');
                out.push(char::from(byte));
            }
            Some(byte @ 0x20..=0x7e) => out.push(char::from(byte)),
            _ => {
                out.push_str(&format!("\\x{unit:x}"));
                escape_next_if_hex = true;
            }
        }
    }
    if needs_quotes || out.starts_with(' ') || out.ends_with(' ') {
        out = format!("\"{out}\"");
    }
    out
}

fn unescape(raw: &str) -> String {
    let mut units: Vec<u16> = Vec::new();
    // Length without the unquoted white space at the end.
    let mut keep = 0;
    let mut quoted = false;
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                continue;
            }
            ';' if !quoted => break,
            '\\' => {
                let Some(escaped) = chars.next() else { break };
                let unit = match escaped {
                    'a' => 0x07,
                    'b' => 0x08,
                    'f' => 0x0c,
                    'n' => 0x0a,
                    'r' => 0x0d,
                    't' => 0x09,
                    'v' => 0x0b,
                    '"' => u16::from(b'"'),
                    '\'' => u16::from(b'\''),
                    '?' => u16::from(b'?'),
                    '\\' => u16::from(b'\\'),
                    'x' => {
                        let mut value: u16 = 0;
                        while let Some(digit) = chars.peek().and_then(|c| c.to_digit(16)) {
                            value = value.wrapping_mul(16).wrapping_add(digit as u16);
                            chars.next();
                        }
                        value
                    }
                    '0'..='7' => {
                        let mut value = escaped as u16 - u16::from(b'0');
                        while let Some(digit) = chars.peek().and_then(|c| c.to_digit(8)) {
                            value = value.wrapping_mul(8).wrapping_add(digit as u16);
                            chars.next();
                        }
                        value
                    }
                    _ => continue,
                };
                units.push(unit);
                keep = units.len();
            }
            _ => {
                units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
                if quoted || !c.is_whitespace() {
                    keep = units.len();
                }
            }
        }
    }

    units.truncate(keep);
    let value = String::from_utf16_lossy(&units);
    match value.strip_prefix("@@") {
        Some(rest) => format!("@{rest}"),
        None => value,
    }
}

/// Where the settings file can live.
#[derive(Debug, Clone)]
pub struct Locations {
    /// The per-user configuration file.
    pub local: PathBuf,
    /// The file next to the app; `None` where portable mode is not offered.
    pub portable: Option<PathBuf>,
}

/// Values for keys that are not in the file yet.
#[derive(Debug, Clone)]
pub struct Defaults {
    pub port: String,
    pub password: String,
    pub path: String,
    pub start_at_login: bool,
}

impl Defaults {
    /// A random port and password, as each new installation gets.
    pub fn random(path: String, start_at_login: bool) -> Self {
        let mut rng = rand::rng();
        Self {
            port: rng.random_range(40_000..65_535_u32).to_string(),
            password: format!("fpass-{}", rng.random_range(100_000..999_999_u32)),
            path,
            start_at_login,
        }
    }
}

#[derive(Debug)]
pub struct Store {
    locations: Locations,
    active: PathBuf,
    ini: Ini,
}

impl Store {
    /// Loads the portable file if there is one, else the per-user file, and
    /// fills in missing keys. The second value reports a failure to save,
    /// which does not stop the app.
    ///
    /// A file that exists but cannot be read is an error: carrying on would
    /// replace the user's settings with new ones.
    pub fn open(
        locations: Locations,
        defaults: &Defaults,
    ) -> io::Result<(Self, Option<io::Error>)> {
        let active = match &locations.portable {
            Some(portable) if portable.is_file() => portable.clone(),
            _ => locations.local.clone(),
        };
        let ini = match fs::read(&active) {
            Ok(bytes) => Ini::parse(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ini::default(),
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("Could not read {}: {error}", active.display()),
                ));
            }
        };
        let mut store = Self {
            locations,
            active,
            ini,
        };

        let start_at_login = defaults.start_at_login.to_string();
        for (key, value) in [
            (SERVER_ADDR, "127.0.0.1"),
            (SERVER_PORT, defaults.port.as_str()),
            (SERVER_PATH, defaults.path.as_str()),
            (SERVER_USER, "floccus"),
            (SERVER_PASSWD, defaults.password.as_str()),
            (START_AT_LOGIN, start_at_login.as_str()),
            (START_MINIMIZED, "false"),
            (HIDE_TO_TRAY, "false"),
            (SHARED_NETWORK, "false"),
            (CHECK_UPDATES, "true"),
        ] {
            if store.ini.get(key).is_none() {
                store.ini.set(key, value);
            }
        }
        // Says where the settings actually are, whatever the file claimed.
        let portable = store.is_portable().to_string();
        store.ini.set(PORTABLE_MODE, &portable);

        let failure = store.save().err();
        Ok((store, failure))
    }

    pub fn get(&self, key: &str) -> String {
        self.ini.get(key).unwrap_or_default()
    }

    /// Reads a boolean the way `QVariant::toBool` does.
    pub fn get_bool(&self, key: &str) -> bool {
        let value = self.get(key);
        !(value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false"))
    }

    pub fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        self.ini.set(key, value);
        self.save()
    }

    pub fn set_bool(&mut self, key: &str, value: bool) -> io::Result<()> {
        self.set(key, if value { "true" } else { "false" })
    }

    pub fn path(&self) -> &Path {
        &self.active
    }

    pub fn is_portable(&self) -> bool {
        self.locations.portable.as_ref() == Some(&self.active)
    }

    pub fn portable_available(&self) -> bool {
        self.locations.portable.is_some()
    }

    /// Moves the settings file next to the app, or back. Nothing changes if
    /// this fails.
    pub fn set_portable(&mut self, portable: bool) -> io::Result<()> {
        if portable == self.is_portable() {
            return Ok(());
        }
        let target = if portable {
            self.locations.portable.clone().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::Unsupported,
                    "portable mode is not available here",
                )
            })?
        } else {
            self.locations.local.clone()
        };

        let mut ini = self.ini.clone();
        ini.set(PORTABLE_MODE, if portable { "true" } else { "false" });
        write_atomic(&target, &ini.serialize())?;

        match fs::remove_file(&self.active) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            // A portable file that stays behind would win at the next start.
            Err(error) if !portable => return Err(error),
            Err(error) => eprintln!("Could not remove {}: {error}", self.active.display()),
        }
        self.active = target;
        self.ini = ini;
        Ok(())
    }

    fn save(&self) -> io::Result<()> {
        write_atomic(&self.active, &self.ini.serialize())
    }
}

/// Replaces `path` in one step, so a crash cannot leave half a file.
fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(directory)?;

    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(".tmp");
    let temporary = directory.join(name);

    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // The file holds the server password.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);

    let written = options
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(contents.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file as the Qt app writes it.
    const QT_FILE: &str = "[General]\r
hidetosystray=true\r
portablemode=false\r
serveraddr=127.0.0.1\r
serverpasswd=fpass-338982\r
serverpath=C:/Users/Jos\\xe9/My Bookmarks\r
serverport=52491\r
serveruser=floccus\r
sharednetwork=false\r
startatlogin=false\r
startminimized=true\r
";

    fn defaults() -> Defaults {
        Defaults {
            port: "41000".into(),
            password: "fpass-123456".into(),
            path: "C:/app".into(),
            start_at_login: false,
        }
    }

    fn locations(root: &Path) -> Locations {
        Locations {
            local: root.join("config").join("settings.ini"),
            portable: Some(root.join("app").join(PORTABLE_FILE_NAME)),
        }
    }

    fn open(locations: &Locations) -> Store {
        let (store, failure) = Store::open(locations.clone(), &defaults()).unwrap();
        assert!(failure.is_none(), "{failure:?}");
        store
    }

    #[test]
    fn reads_a_file_written_by_qt() {
        let ini = Ini::parse(QT_FILE.as_bytes());
        assert_eq!(ini.get(SERVER_PATH).unwrap(), "C:/Users/José/My Bookmarks");
        assert_eq!(ini.get(SERVER_PORT).unwrap(), "52491");
        assert_eq!(ini.get(HIDE_TO_TRAY).unwrap(), "true");
    }

    #[test]
    fn escapes_like_qt() {
        for (value, written) in [
            ("C:/Bookmarks", "C:/Bookmarks"),
            ("C:\\a", "C:\\\\a"),
            ("José", "Jos\\xe9"),
            // The `a` would otherwise extend the escape before it.
            ("éa", "\\xe9\\x61"),
            ("a;b", "\"a;b\""),
            ("a,b=c", "\"a,b=c\""),
            (" padded ", "\" padded \""),
            ("@home", "@@home"),
            ("say \"hi\"", "say \\\"hi\\\""),
            ("😀", "\\xd83d\\xde00"),
            ("a\tb\nc", "a\\tb\\nc"),
        ] {
            assert_eq!(escape(value), written, "{value:?}");
            assert_eq!(unescape(written), value, "{written:?}");
        }
    }

    #[test]
    fn keeps_what_it_does_not_understand() {
        let text = "[General]\nfuture=@Variant(\\0\\0)\n\n[window]\nsize=@Size(1 2)\n";
        let mut ini = Ini::parse(text.as_bytes());
        ini.set(SERVER_PORT, "1");
        let written = ini.serialize();
        assert!(written.contains("future=@Variant(\\0\\0)"), "{written}");
        assert!(written.contains("[window]"), "{written}");
        assert!(written.contains("size=@Size(1 2)"), "{written}");
        assert_eq!(Ini::parse(written.as_bytes()), ini);
    }

    #[test]
    fn a_new_installation_gets_defaults() {
        let root = tempfile::tempdir().unwrap();
        let locations = locations(root.path());
        let store = open(&locations);
        assert_eq!(store.path(), locations.local);
        assert_eq!(store.get(SERVER_ADDR), "127.0.0.1");
        assert_eq!(store.get(SERVER_PORT), "41000");
        assert_eq!(store.get(SERVER_USER), "floccus");
        assert_eq!(store.get(SERVER_PASSWD), "fpass-123456");
        assert!(!store.get_bool(PORTABLE_MODE));
        assert!(!locations.portable.unwrap().exists());
    }

    #[test]
    fn existing_values_are_kept() {
        let root = tempfile::tempdir().unwrap();
        let locations = locations(root.path());
        fs::create_dir_all(locations.local.parent().unwrap()).unwrap();
        fs::write(&locations.local, QT_FILE).unwrap();

        let store = open(&locations);
        assert_eq!(store.get(SERVER_PASSWD), "fpass-338982");
        assert!(store.get_bool(START_MINIMIZED));
        let again = open(&locations);
        assert_eq!(again.get(SERVER_PATH), "C:/Users/José/My Bookmarks");
    }

    #[test]
    fn random_defaults_are_in_range() {
        for _ in 0..200 {
            let defaults = Defaults::random(String::new(), false);
            let port: u32 = defaults.port.parse().unwrap();
            assert!((40_000..65_535).contains(&port));
            let digits = defaults.password.strip_prefix("fpass-").unwrap();
            assert_eq!(digits.len(), 6);
        }
    }

    #[test]
    fn a_portable_file_wins() {
        let root = tempfile::tempdir().unwrap();
        let locations = locations(root.path());
        let portable = locations.portable.clone().unwrap();
        fs::create_dir_all(portable.parent().unwrap()).unwrap();
        fs::write(&portable, QT_FILE).unwrap();

        let store = open(&locations);
        assert!(store.is_portable());
        assert!(store.get_bool(PORTABLE_MODE));
        assert_eq!(store.get(SERVER_PORT), "52491");
        assert!(!locations.local.exists());
    }

    #[test]
    fn portable_mode_moves_the_file_both_ways() {
        let root = tempfile::tempdir().unwrap();
        let locations = locations(root.path());
        let portable = locations.portable.clone().unwrap();
        let mut store = open(&locations);
        store.set(SERVER_PORT, "12345").unwrap();

        store.set_portable(true).unwrap();
        assert!(portable.is_file() && !locations.local.exists());
        assert_eq!(open(&locations).get(SERVER_PORT), "12345");

        store.set_portable(false).unwrap();
        assert!(!portable.exists() && locations.local.is_file());
        assert_eq!(open(&locations).get(SERVER_PORT), "12345");
        assert!(!store.get_bool(PORTABLE_MODE));
    }

    #[test]
    fn a_failed_move_changes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let mut locations = locations(root.path());
        // A file where a folder is needed, so writing there fails.
        fs::write(root.path().join("blocked"), "").unwrap();
        locations.portable = Some(root.path().join("blocked").join(PORTABLE_FILE_NAME));

        let mut store = open(&locations);
        assert!(store.set_portable(true).is_err());
        assert!(!store.is_portable());
        assert!(!store.get_bool(PORTABLE_MODE));
        assert!(locations.local.is_file());
    }

    #[test]
    fn portable_mode_can_be_unavailable() {
        let root = tempfile::tempdir().unwrap();
        let mut locations = locations(root.path());
        locations.portable = None;
        let mut store = open(&locations);
        assert!(!store.portable_available());
        assert!(store.set_portable(true).is_err());
    }

    #[test]
    fn an_unreadable_file_is_not_replaced() {
        let root = tempfile::tempdir().unwrap();
        let locations = locations(root.path());
        // Reading a folder as a file fails with something other than NotFound.
        fs::create_dir_all(&locations.local).unwrap();
        assert!(Store::open(locations, &defaults()).is_err());
    }
}
