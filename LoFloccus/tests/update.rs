//! Checking for and installing an update, against a stand-in for GitHub on
//! loopback.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead as _, BufReader, Cursor, Write as _};
use std::net::TcpListener;
use std::path::Path;

use lofloccus::update::{InstallError, Platform, Updater};
use sha2::{Digest as _, Sha256};

const NEWEST: &str = "9.1.0";
const NEW_PROGRAM: &[u8] = b"the new program";
const OLD_PROGRAM: &[u8] = b"the old program";

/// A zip holding `files`.
fn zip_of(files: &[&str]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in files {
        let options = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
        zip.start_file(*name, options).unwrap();
        zip.write_all(NEW_PROGRAM).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn tar_gz_of(file: &str) -> Vec<u8> {
    let gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(gzip);
    let mut header = tar::Header::new_gnu();
    header.set_size(NEW_PROGRAM.len() as u64);
    header.set_mode(0o755);
    tar.append_data(&mut header, file, NEW_PROGRAM).unwrap();
    tar.into_inner().unwrap().finish().unwrap()
}

/// The package the release workflow makes for `platform`.
fn package(platform: Platform) -> Vec<u8> {
    let name = platform.package(NEWEST);
    match platform {
        Platform::Windows => zip_of(&["LoFloccus.exe", "LICENSE"]),
        Platform::MacOs => zip_of(&[
            "LoFloccus.app/Contents/MacOS/LoFloccus",
            "LoFloccus.app/Contents/Info.plist",
        ]),
        Platform::Linux => {
            let folder = name.strip_suffix(".tar.gz").unwrap();
            tar_gz_of(&format!("{folder}/LoFloccus"))
        }
    }
}

/// Serves one release, `NEWEST`, with `package` and the checksum of
/// `summed`. Returns the address to use as GitHub's.
fn github(name: String, package: Vec<u8>, summed: &[u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let checksum: String = Sha256::digest(summed)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let release = format!(
        r#"{{"tag_name":"{NEWEST}","name":"{NEWEST}","created_at":"2026-01-01T00:00:00Z",
        "assets":[{{"name":"{name}","url":"{base}/package"}},
                  {{"name":"SHA256SUMS.txt","url":"{base}/sums"}}]}}"#
    );
    let repository = "/repos/TCB13/LoFloccus/releases";
    let pages: HashMap<String, Vec<u8>> = HashMap::from([
        (format!("{repository}/latest"), release.clone().into_bytes()),
        (format!("{repository}/tags/{NEWEST}"), release.into_bytes()),
        ("/package".to_owned(), package),
        (
            "/sums".to_owned(),
            format!("{checksum}  {name}\n").into_bytes(),
        ),
    ]);

    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let request = lines.next().unwrap().unwrap();
            // Read the rest of the request, so that closing does not reset.
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let path = request.split(' ').nth(1).unwrap();
            let (status, body) = match pages.get(path) {
                Some(body) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", &b""[..]),
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
        }
    });
    base
}

/// An installed copy in `folder`, and an updater for it.
fn installed(folder: &Path, platform: Platform, api_url: String) -> Updater {
    let program = match platform {
        Platform::MacOs => folder.join("LoFloccus.app/Contents/MacOS/LoFloccus"),
        Platform::Windows => folder.join("LoFloccus.exe"),
        Platform::Linux => folder.join("LoFloccus"),
    };
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::write(&program, OLD_PROGRAM).unwrap();
    Updater {
        api_url: Some(api_url),
        current_version: "1.4.1".into(),
        program,
        platform,
    }
}

fn serving(platform: Platform) -> String {
    let package = package(platform);
    github(platform.package(NEWEST), package.clone(), &package)
}

const PLATFORMS: [Platform; 3] = [Platform::Windows, Platform::MacOs, Platform::Linux];

#[test]
fn package_names_match_the_release_workflow() {
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    assert_eq!(
        Platform::Windows.package("1.5.0"),
        format!("LoFloccus-1-5-0-Win-{arch}.zip")
    );
    assert_eq!(
        Platform::MacOs.package("1.5.0"),
        "LoFloccus-1-5-0-macOS.zip"
    );
    assert_eq!(
        Platform::Linux.package("1.5.0"),
        format!("LoFloccus-1-5-0-Linux-{arch}.tar.gz")
    );
}

#[test]
fn only_a_newer_release_is_offered() {
    let folder = tempfile::tempdir().unwrap();
    let mut updater = installed(folder.path(), Platform::Windows, serving(Platform::Windows));
    assert_eq!(updater.check().unwrap(), Some(NEWEST.to_owned()));
    for current in [NEWEST, "10.0.0"] {
        updater.current_version = current.into();
        assert_eq!(updater.check().unwrap(), None, "{current}");
    }
}

#[test]
fn an_unreachable_server_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    // Nothing listens once the listener is dropped.
    let address = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let updater = installed(
        folder.path(),
        Platform::Windows,
        format!("http://{address}"),
    );
    assert!(updater.check().is_err());
}

#[test]
fn installing_replaces_the_program_on_every_platform() {
    for platform in PLATFORMS {
        let folder = tempfile::tempdir().unwrap();
        let updater = installed(folder.path(), platform, serving(platform));
        updater.install(NEWEST).unwrap();
        assert_eq!(
            fs::read(&updater.program).unwrap(),
            NEW_PROGRAM,
            "{platform:?}"
        );
    }
}

#[test]
fn a_download_that_does_not_match_its_checksum_is_not_installed() {
    for platform in PLATFORMS {
        let folder = tempfile::tempdir().unwrap();
        let server = github(platform.package(NEWEST), package(platform), b"other");
        let updater = installed(folder.path(), platform, server);
        let error = updater.install(NEWEST).unwrap_err();
        assert!(matches!(error, InstallError::Failed(_)), "{error:?}");
        assert_eq!(
            fs::read(&updater.program).unwrap(),
            OLD_PROGRAM,
            "{platform:?}"
        );
    }
}

#[test]
fn a_mac_program_outside_an_app_is_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let mut updater = installed(folder.path(), Platform::MacOs, serving(Platform::MacOs));
    updater.program = folder.path().join("target/release/LoFloccus");
    let error = updater.install(NEWEST).unwrap_err();
    assert!(matches!(error, InstallError::CannotReplace(_)), "{error:?}");
}

/// Asks the real GitHub, and installs the published release over a stand-in
/// file in a temporary folder. Run by hand:
/// `cargo test --test update -- --ignored`
#[test]
#[ignore = "needs the internet"]
fn the_published_release_can_be_installed() {
    let folder = tempfile::tempdir().unwrap();
    let mut updater = installed(folder.path(), Platform::CURRENT, String::new());
    updater.api_url = None;
    updater.current_version = "0.0.1".into();
    let version = updater.check().unwrap().expect("a published release");
    println!("Published: {version}");
    updater.install(&version).unwrap();
    let size = fs::metadata(&updater.program).unwrap().len();
    println!("Installed {size} bytes over the stand-in");
    assert!(size > 1_000_000);
}
