//! Access policy: decides which requests may reach the WebDAV handler.
//!
//! The request path and the `Destination` header are parsed once, with the same
//! parser `dav-server` uses, and the rules are applied to that normalised,
//! percent-decoded result. The caller then forwards the *re-encoded* result, so
//! the handler cannot read a path differently from how it was judged here.

use std::fs;
use std::path::{Path, PathBuf};

use dav_server::davpath::DavPath;
use http::header::HOST;
use http::{HeaderMap, Method, Uri};

/// Files Floccus may read and write. Case-sensitive.
///
/// `.html.lock` and `.htm.lock` are what Floccus uses to lock HTML bookmark files.
pub const ALLOWED_SUFFIXES: [&str; 7] = [
    ".xbel",
    ".xbel.lock",
    ".html",
    ".html.lock",
    ".htm",
    ".htm.lock",
    ".temp",
];

pub const FORBIDDEN_MESSAGE: &str = "LoFloccus: unauthorized filesystem access detected. LoFloccus WebDAV server is restricted to '*.xbel', '*.xbel.lock', '*.html', '*.html.lock', '*.htm', '*.htm.lock' and '*.temp' files.";

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Outside what Floccus is allowed to touch (401, as the Go server answered).
    Forbidden,
    /// Missing or unreadable `Destination` header (400).
    BadDestination,
    /// `Destination` names another host (502).
    ForeignHost,
    /// Source and destination are the same file (403).
    SameFile,
    /// Method the server does not offer (405).
    Method,
}

/// What is safe to hand to the WebDAV handler.
#[derive(Debug, PartialEq, Eq)]
pub struct Checked {
    /// Re-encoded request path.
    pub path: String,
    /// Re-encoded `Destination` path, for `MOVE` and `COPY`.
    pub destination: Option<String>,
}

struct Target {
    davpath: DavPath,
    /// Decoded, normalised, starting with `/`.
    decoded: String,
}

impl Target {
    fn is_root(&self) -> bool {
        self.decoded == "/"
    }

    fn file(&self, root: &Path) -> PathBuf {
        root.join(&self.decoded[1..])
    }
}

pub fn check(
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
    root: &Path,
) -> Result<Checked, Refusal> {
    let source = target(uri)?;

    if source.is_root() {
        if !matches!(method.as_str(), "HEAD" | "PROPFIND" | "OPTIONS") {
            return Err(Refusal::Forbidden);
        }
    } else if !has_allowed_suffix(&source.decoded) {
        return Err(Refusal::Forbidden);
    }

    let mut destination = None;
    match method.as_str() {
        "GET" | "HEAD" | "OPTIONS" | "PROPFIND" | "PROPPATCH" | "LOCK" | "UNLOCK" => {}
        "PUT" | "DELETE" => refuse_directory(&source, root)?,
        "MOVE" | "COPY" => {
            let other = destination_target(headers)?;
            if other.is_root() || !has_allowed_suffix(&other.decoded) {
                return Err(Refusal::Forbidden);
            }
            refuse_directory(&source, root)?;
            refuse_directory(&other, root)?;
            refuse_same_file(&source, &other, root)?;
            destination = Some(other.davpath.as_url_string());
        }
        // Floccus never creates folders.
        "MKCOL" => return Err(Refusal::Forbidden),
        _ => return Err(Refusal::Method),
    }

    Ok(Checked {
        path: source.davpath.as_url_string(),
        destination,
    })
}

/// Parses and vets a request path, without looking at what kind of file it names.
fn target(uri: &Uri) -> Result<Target, Refusal> {
    // A query string never names a file. Floccus sends none, and accepting one
    // is how the suffix check used to be bypassed.
    if uri.query().is_some() {
        return Err(Refusal::Forbidden);
    }
    let davpath = DavPath::new(uri.path()).map_err(|_| Refusal::Forbidden)?;
    // Must be UTF-8: `dav-server` panics on anything else under Windows.
    let decoded = std::str::from_utf8(davpath.as_bytes())
        .map_err(|_| Refusal::Forbidden)?
        .to_owned();
    if decoded.chars().any(|c| c.is_control() || c == '\\') {
        return Err(Refusal::Forbidden);
    }
    if cfg!(windows) && !decoded.split('/').all(is_safe_windows_segment) {
        return Err(Refusal::Forbidden);
    }
    Ok(Target { davpath, decoded })
}

fn destination_target(headers: &HeaderMap) -> Result<Target, Refusal> {
    let mut values = headers.get_all("destination").iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return Err(Refusal::BadDestination);
    };
    let text = value.to_str().map_err(|_| Refusal::BadDestination)?;
    // `Uri` drops fragments silently, so refuse them before parsing.
    if text.contains('#') {
        return Err(Refusal::Forbidden);
    }
    let uri: Uri = text.parse().map_err(|_| Refusal::BadDestination)?;

    if let Some(authority) = uri.authority() {
        if !matches!(uri.scheme_str(), Some("http" | "https")) {
            return Err(Refusal::BadDestination);
        }
        let authority = authority.as_str();
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        let same_host = headers
            .get(HOST)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|own| own.eq_ignore_ascii_case(host));
        if !same_host {
            return Err(Refusal::ForeignHost);
        }
    } else if !text.starts_with('/') {
        return Err(Refusal::BadDestination);
    }

    target(&uri)
}

fn has_allowed_suffix(path: &str) -> bool {
    ALLOWED_SUFFIXES.iter().any(|suffix| path.ends_with(suffix))
}

/// Writing, moving or deleting never applies to a folder.
fn refuse_directory(target: &Target, root: &Path) -> Result<(), Refusal> {
    match fs::metadata(target.file(root)) {
        Ok(metadata) if metadata.is_dir() => Err(Refusal::Forbidden),
        _ => Ok(()),
    }
}

/// `MOVE` and `COPY` delete an existing destination first, so a destination that
/// is the source under another spelling would destroy the file.
fn refuse_same_file(source: &Target, destination: &Target, root: &Path) -> Result<(), Refusal> {
    let source = fs::canonicalize(source.file(root));
    let destination = fs::canonicalize(destination.file(root));
    match (source, destination) {
        (Ok(a), Ok(b)) if a == b => Err(Refusal::SameFile),
        _ => Ok(()),
    }
}

/// Rejects names Windows treats as something other than an ordinary file.
fn is_safe_windows_segment(segment: &str) -> bool {
    if segment.is_empty() {
        return true;
    }
    // `:` opens alternate data streams; trailing dots and spaces are stripped.
    if segment.contains(':') || segment.ends_with('.') || segment.ends_with(' ') {
        return false;
    }
    // Device names stay devices with any extension, e.g. `NUL.xbel`.
    let stem = segment
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ');
    let stem = stem.to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    match stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
    {
        Some(number) => !matches!(
            number,
            "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        ),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::HeaderValue;

    fn run(method: &str, uri: &str, destination: Option<&str>) -> Result<Checked, Refusal> {
        let root = tempfile::tempdir().unwrap();
        run_in(root.path(), method, uri, destination)
    }

    fn run_in(
        root: &Path,
        method: &str,
        uri: &str,
        destination: Option<&str>,
    ) -> Result<Checked, Refusal> {
        let mut headers = HeaderMap::new();
        headers.insert(HOST, HeaderValue::from_static("127.0.0.1:5000"));
        if let Some(destination) = destination {
            headers.insert("destination", HeaderValue::from_str(destination).unwrap());
        }
        let method = Method::from_bytes(method.as_bytes()).unwrap();
        check(&method, &uri.parse().unwrap(), &headers, root)
    }

    #[test]
    fn allows_the_files_floccus_uses() {
        for path in [
            "/bookmarks.xbel",
            "/bookmarks.xbel.lock",
            "/bookmarks.xbel.temp",
            "/bookmarks.html",
            "/bookmarks.html.lock",
            "/bookmarks.html.temp",
            "/bookmarks.htm",
            "/bookmarks.htm.lock",
            "/sub/dir/bookmarks.xbel",
            "/My%20Bookmarks.xbel",
            "/%C3%A9t%C3%A9.xbel",
        ] {
            for method in ["GET", "HEAD", "PUT", "DELETE", "PROPFIND", "LOCK"] {
                assert!(run(method, path, None).is_ok(), "{method} {path}");
            }
        }
    }

    #[test]
    fn refuses_other_files() {
        for path in [
            "/secret.txt",
            "/a.exe",
            "/a.XBEL",
            "/a.xbel.bak",
            "/xbel",
            "/a.xbel/",
            "/lofloccus-settings.ini",
        ] {
            assert_eq!(run("GET", path, None), Err(Refusal::Forbidden), "{path}");
        }
    }

    #[test]
    fn refuses_query_strings() {
        for path in [
            "/secret.txt?.xbel",
            "/evil.exe?x=.xbel",
            "/a.xbel?",
            "/a.xbel?t=1",
            "/?.xbel",
        ] {
            assert_eq!(run("GET", path, None), Err(Refusal::Forbidden), "{path}");
        }
    }

    #[test]
    fn judges_the_decoded_path() {
        for path in [
            "/a.exe%3F.xbel/..",
            "/x.xbel/../secret.txt",
            "/x.xbel/%2e%2e/secret.txt",
            "/../a.xbel",
            "/%2e%2e/a.xbel",
            "/..%5Ca.xbel",
            "/a%2Fb.xbel",
            "/a%00.xbel",
            "/a%0A.xbel",
            "/%FF.xbel",
            "/C:/a.xbel",
        ] {
            assert_eq!(run("GET", path, None), Err(Refusal::Forbidden), "{path}");
        }
        // An encoded `?` is part of the file name, so the suffix still applies.
        assert_eq!(run("GET", "/a.exe%3F", None), Err(Refusal::Forbidden));
    }

    #[cfg(windows)]
    #[test]
    fn refuses_windows_special_names() {
        for path in [
            "/secret.txt:x.xbel",
            "/a.txt::$DATA.xbel",
            "/NUL.xbel",
            "/con.xbel",
            "/com1.html",
            "/LPT9.temp",
            "/dir./a.xbel",
            "/dir%20/a.xbel",
            "/AUX%20.xbel",
        ] {
            assert_eq!(run("PUT", path, None), Err(Refusal::Forbidden), "{path}");
        }
        for path in ["/console.xbel", "/com10.xbel", "/nullable.xbel", "/.xbel"] {
            assert!(run("PUT", path, None).is_ok(), "{path}");
        }
    }

    #[test]
    fn root_is_read_only() {
        for method in ["HEAD", "PROPFIND", "OPTIONS"] {
            assert!(run(method, "/", None).is_ok(), "{method}");
        }
        for method in ["GET", "PUT", "DELETE", "MOVE", "MKCOL", "LOCK", "PROPPATCH"] {
            assert_eq!(run(method, "/", None), Err(Refusal::Forbidden), "{method}");
        }
    }

    #[test]
    fn move_checks_the_destination() {
        for method in ["MOVE", "COPY"] {
            let checked = run(
                method,
                "/a.xbel.temp",
                Some("http://127.0.0.1:5000/my%20dir/a.xbel"),
            )
            .unwrap();
            assert_eq!(checked.destination.as_deref(), Some("/my%20dir/a.xbel"));
            assert!(run(method, "/a.xbel.temp", Some("/a.xbel")).is_ok());

            for destination in [
                "/renamed.bat",
                "/",
                "http://127.0.0.1:5000/",
                "/evil.exe?.xbel",
                "/a.xbel#frag",
                "/x.xbel/../evil.exe",
            ] {
                assert_eq!(
                    run(method, "/a.xbel.temp", Some(destination)),
                    Err(Refusal::Forbidden),
                    "{method} -> {destination}"
                );
            }
            assert_eq!(
                run(method, "/a.xbel", Some("http://evil.example/b.xbel")),
                Err(Refusal::ForeignHost)
            );
            assert_eq!(
                run(method, "/a.xbel", Some("ftp://127.0.0.1:5000/b.xbel")),
                Err(Refusal::BadDestination)
            );
            assert_eq!(
                run(method, "/a.xbel", Some("b.xbel")),
                Err(Refusal::BadDestination)
            );
            assert_eq!(run(method, "/a.xbel", None), Err(Refusal::BadDestination));
        }
    }

    #[test]
    fn folders_are_never_modified() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs.xbel")).unwrap();
        fs::write(root.path().join("a.xbel"), "a").unwrap();
        for method in ["PUT", "DELETE"] {
            assert_eq!(
                run_in(root.path(), method, "/docs.xbel", None),
                Err(Refusal::Forbidden)
            );
        }
        for (source, destination) in [("/docs.xbel", "/b.xbel"), ("/a.xbel", "/docs.xbel")] {
            assert_eq!(
                run_in(root.path(), "MOVE", source, Some(destination)),
                Err(Refusal::Forbidden)
            );
        }
        assert_eq!(run("MKCOL", "/new.xbel", None), Err(Refusal::Forbidden));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn a_file_cannot_be_moved_onto_itself_by_another_spelling() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("a.xbel"), "a").unwrap();
        assert_eq!(
            run_in(root.path(), "MOVE", "/a.xbel", Some("/A.xbel")),
            Err(Refusal::SameFile)
        );
    }

    #[test]
    fn other_methods_are_refused() {
        for method in ["POST", "PATCH", "TRACE", "REPORT"] {
            assert_eq!(
                run(method, "/a.xbel", None),
                Err(Refusal::Method),
                "{method}"
            );
        }
    }
}
