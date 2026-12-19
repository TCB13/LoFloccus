//! The WebDAV server over a real loopback connection.

use std::fs;
use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use lofloccus::server::{Config, Server, StartError};
use tempfile::TempDir;

const USER: &str = "floccus";
const PASSWORD: &str = "fpass-123456";

struct Fixture {
    server: Server,
    folder: TempDir,
}

struct Reply {
    status: u16,
    head: String,
    body: String,
}

fn config(root: &Path, port: &str) -> Config {
    Config {
        address: "127.0.0.1".into(),
        port: port.into(),
        root: root.to_path_buf(),
        user: USER.into(),
        password: PASSWORD.into(),
    }
}

impl Fixture {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        // Port 0: any free port.
        let server = Server::start(config(folder.path(), "0")).unwrap();
        Self { server, folder }
    }

    /// Sends one request with the right credentials unless `headers` has its own.
    fn send(&self, method: &str, target: &str, headers: &[(&str, &str)], body: &str) -> Reply {
        let address = self.server.address();
        let mut request = format!(
            "{method} {target} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        if !headers.iter().any(|(name, _)| *name == "Authorization") {
            let token = STANDARD.encode(format!("{USER}:{PASSWORD}"));
            request.push_str(&format!("Authorization: Basic {token}\r\n"));
        }
        for (name, value) in headers {
            if !value.is_empty() {
                request.push_str(&format!("{name}: {value}\r\n"));
            }
        }
        request.push_str("\r\n");
        request.push_str(body);

        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).unwrap();
        let reply = String::from_utf8_lossy(&reply);
        let (head, body) = reply.split_once("\r\n\r\n").expect("an HTTP reply");
        Reply {
            status: head[9..12].parse().unwrap(),
            head: head.to_ascii_lowercase(),
            body: body.to_owned(),
        }
    }

    fn get(&self, target: &str) -> Reply {
        self.send("GET", target, &[], "")
    }

    fn put(&self, target: &str, body: &str) -> Reply {
        self.send("PUT", target, &[], body)
    }

    fn move_to(&self, source: &str, destination: &str) -> Reply {
        let destination = format!("http://{}{destination}", self.server.address());
        self.send(
            "MOVE",
            source,
            &[("Destination", &destination), ("Overwrite", "T")],
            "",
        )
    }

    fn write(&self, name: &str, contents: &str) {
        let path = self.folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.folder.path().join(name)).ok()
    }

    fn exists(&self, name: &str) -> bool {
        self.folder.path().join(name).exists()
    }
}

#[test]
fn credentials_are_required() {
    let fixture = Fixture::new();
    fixture.write("a.xbel", "data");

    let reply = fixture.send("GET", "/a.xbel", &[("Authorization", "")], "");
    assert_eq!(reply.status, 401);
    assert!(
        reply
            .head
            .contains("www-authenticate: basic realm=\"restricted\""),
        "{}",
        reply.head
    );
    assert!(!reply.body.contains("data"));

    let wrong = format!("Basic {}", STANDARD.encode("floccus:nope"));
    let reply = fixture.send("GET", "/a.xbel", &[("Authorization", &wrong)], "");
    assert_eq!(reply.status, 401);
    assert_eq!(reply.body, "WebDAV: need authorized!\n");

    assert_eq!(fixture.get("/a.xbel").body, "data");
}

/// The requests of Floccus's WebDAV adapter in a browser.
fn browser_sync(fixture: &Fixture, file: &str, content: &str) {
    let lock = format!("/{file}.lock");
    let main = format!("/{file}");
    let temp = format!("/{file}.temp");

    assert_eq!(fixture.get(&lock).status, 404);
    let reply = fixture.put(&lock, "<html><body>I am a lock file</body></html>");
    assert!(matches!(reply.status, 201 | 204), "{}", reply.status);

    let existed = fixture.get(&main).status == 200;
    assert!(matches!(fixture.put(&temp, content).status, 201 | 204));
    let reply = fixture.send("PROPFIND", &temp, &[("Depth", "0")], "");
    assert_eq!(reply.status, 207);
    // Floccus reads the size to verify the upload.
    let length = format!("<D:getcontentlength>{}</D:getcontentlength>", content.len());
    assert!(reply.body.contains(&length), "{}", reply.body);

    let reply = fixture.move_to(&temp, &main);
    assert_eq!(reply.status, if existed { 204 } else { 201 });
    assert_eq!(
        fixture
            .send("PROPFIND", &main, &[("Depth", "0")], "")
            .status,
        207
    );
    assert_eq!(fixture.send("DELETE", &lock, &[], "").status, 204);
    assert_eq!(fixture.get(&main).body, content);
}

#[test]
fn floccus_can_sync_xbel_and_html() {
    let fixture = Fixture::new();
    for file in ["bookmarks.xbel", "bookmarks.html"] {
        browser_sync(&fixture, file, "first version");
        browser_sync(&fixture, file, "second");
        assert_eq!(fixture.read(file).as_deref(), Some("second"));
        assert!(!fixture.exists(&format!("{file}.temp")));
        assert!(!fixture.exists(&format!("{file}.lock")));
    }
}

#[test]
fn names_with_spaces_and_folders_work() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.folder.path().join("my folder")).unwrap();
    browser_sync(&fixture, "my%20folder/caf%C3%A9%20list.xbel", "content");
    assert_eq!(
        fixture.read("my folder/café list.xbel").as_deref(),
        Some("content")
    );
}

/// Each request that got through the Go server's check.
#[test]
fn the_old_bypasses_are_closed() {
    let fixture = Fixture::new();
    fixture.write("secret.txt", "secret");
    fixture.write("a.xbel", "a");
    fixture.write("photos/2025/img.jpg", "img");
    fixture.write("docs/n.txt", "n");

    let reply = fixture.get("/secret.txt?.xbel");
    assert_eq!(reply.status, 401);
    assert!(!reply.body.contains("secret\n"), "{}", reply.body);

    assert_eq!(fixture.put("/evil.exe?.xbel", "x").status, 401);
    assert!(!fixture.exists("evil.exe"));

    assert_eq!(fixture.move_to("/a.xbel", "/renamed.bat").status, 401);
    assert!(!fixture.exists("renamed.bat"));

    assert_eq!(fixture.move_to("/a.xbel", "/photos").status, 401);
    assert_eq!(fixture.read("photos/2025/img.jpg").as_deref(), Some("img"));

    assert_eq!(fixture.send("DELETE", "/docs?.xbel", &[], "").status, 401);
    assert!(fixture.exists("docs/n.txt"));

    assert_eq!(fixture.read("a.xbel").as_deref(), Some("a"));
}

#[test]
fn hostile_requests_are_refused() {
    let fixture = Fixture::new();
    fixture.write("secret.txt", "secret");
    fixture.write("a.xbel", "a");
    fs::create_dir(fixture.folder.path().join("dir.xbel")).unwrap();

    // Not UTF-8: this would panic inside `dav-server` on Windows.
    assert_eq!(fixture.get("/%FF.xbel").status, 401);
    assert_eq!(fixture.get("/x.xbel/%2e%2e/secret.txt").status, 401);
    assert_eq!(fixture.get("/%2e%2e%2f%2e%2e%2fsecret.xbel").status, 401);
    assert_eq!(fixture.send("MKCOL", "/new.xbel", &[], "").status, 401);
    assert_eq!(fixture.send("DELETE", "/dir.xbel", &[], "").status, 401);
    assert_eq!(fixture.send("POST", "/a.xbel", &[], "x").status, 405);
    assert_eq!(fixture.send("PATCH", "/a.xbel", &[], "x").status, 405);
    let reply = fixture.send(
        "COPY",
        "/a.xbel",
        &[("Destination", "http://evil.example/b.xbel")],
        "",
    );
    assert_eq!(reply.status, 502);
    assert_eq!(fixture.send("MOVE", "/a.xbel", &[], "").status, 400);

    // Still serving.
    assert_eq!(fixture.get("/a.xbel").body, "a");
}

#[test]
fn the_root_can_only_be_looked_at() {
    let fixture = Fixture::new();
    fixture.write("a.xbel", "a");

    assert_eq!(
        fixture.send("PROPFIND", "/", &[("Depth", "0")], "").status,
        207
    );
    let listing = fixture.send("PROPFIND", "/", &[("Depth", "1")], "");
    assert_eq!(listing.status, 207);
    assert!(listing.body.contains("/a.xbel"), "{}", listing.body);
    assert_eq!(
        fixture
            .send("PROPFIND", "/", &[("Depth", "infinity")], "")
            .status,
        403
    );
    assert_eq!(fixture.send("OPTIONS", "/", &[], "").status, 200);
    assert_eq!(fixture.get("/").status, 401);
    assert_eq!(fixture.send("DELETE", "/", &[], "").status, 401);
    assert!(fixture.exists("a.xbel"));
}

#[test]
fn locks_work() {
    let fixture = Fixture::new();
    let body = r#"<?xml version="1.0" encoding="utf-8"?><D:lockinfo xmlns:D="DAV:"><D:lockscope><D:exclusive/></D:lockscope><D:locktype><D:write/></D:locktype></D:lockinfo>"#;
    let reply = fixture.send("LOCK", "/a.xbel", &[], body);
    assert!(matches!(reply.status, 200 | 201), "{}", reply.status);
    let token = reply
        .head
        .lines()
        .find_map(|line| line.strip_prefix("lock-token: "))
        .expect("a lock token")
        .to_owned();
    assert_eq!(fixture.put("/a.xbel", "x").status, 423);
    let reply = fixture.send("UNLOCK", "/a.xbel", &[("Lock-Token", &token)], "");
    assert_eq!(reply.status, 204);
    assert!(matches!(fixture.put("/a.xbel", "x").status, 201 | 204));
}

#[test]
fn stopping_frees_the_port_for_a_restart() {
    let fixture = Fixture::new();
    let port = fixture.server.address().port().to_string();
    let folder = fixture.folder.path().to_path_buf();

    let taken = Server::start(config(&folder, &port));
    assert!(matches!(taken, Err(StartError::InUse(_))));

    // An idle connection, as a browser keeps open, must not delay the stop.
    let _idle = TcpStream::connect(fixture.server.address()).unwrap();
    assert_eq!(fixture.get("/missing.xbel").status, 404);
    let Fixture {
        server,
        folder: keep,
    } = fixture;
    let began = Instant::now();
    drop(server);
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "{:?}",
        began.elapsed()
    );

    let server = Server::start(config(keep.path(), &port)).unwrap();
    let again = Fixture {
        server,
        folder: keep,
    };
    assert_eq!(again.get("/missing.xbel").status, 404);
}

#[test]
fn a_bad_port_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    for port in ["", "abc", "70000"] {
        let result = Server::start(config(folder.path(), port));
        assert!(matches!(result, Err(StartError::Port(_))), "{port:?}");
    }
}
