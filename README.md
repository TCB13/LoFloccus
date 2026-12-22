# LoFloccus
Sync Floccus to a Local Folder!

**LoFloccus** is a small companion app for Floccus that empowers you to sync your bookmarks with whatever service or tool you would like to!

![Windows](https://img.shields.io/badge/Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white)
![Mac OS](https://img.shields.io/badge/mac%20os-000000?style=for-the-badge&logo=apple&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-FCC624?style=for-the-badge&logo=linux&logoColor=black)

![LoFloccus](Screenshots/LoFloccus-1-4-1.png)

## Download LoFloccus

- **Windows** and **macOS**: https://github.com/TCB13/LoFloccus/releases

## Why and How

**Floccus** (https://github.com/marcelklehr/floccus) is a great browser extensions that allows you to sync your browser bookmarks with your selfhosted server (e.g. Nextcloud or a WebDAV server).

Due to browser restrictions, you can't store your browser bookmarks in a local file and then sync it with Dropbox, Syncthing, rsync etc. **LoFloccus** aims to make this possible by introducing a small companion app that is a secure, self-contained WebDAV server.

This tool was designed to:
1) Accept WebDAV connections from the Floccus;
2) Restrict Floccus access to a single directory and read/write access limited to `*.xbel, *.xbel.lock, *.html, *.html.lock, *.htm, *.htm.lock and *.temp` files;
3) Generate a random port, username and password for each setup;
4) Store your XBEL/HTML bookmarks location and other settings across sessions;
5) Minimize to Windows tray / macOS top menu bar;
6) Check for a new release at startup and update itself when you ask (can be turned off).

Enjoy the best of Floccus and combine it with favourite sync tool!

## Compile from Source / Dev Information
LoFloccus is developed with Rust 1.95 or newer. The project is in the `LoFloccus` folder.

1. Install [Rust](https://rustup.rs) (on Windows, also the Visual Studio C++ build tools)
2. Run `cd LoFloccus` and then `cargo build --release`
3. The program is `target/release/LoFloccus` (`LoFloccus.exe` on Windows)

To package it (the version in the zip names uses dashes, as in `LoFloccus-1-2-5-Win-x64.zip`):

- **Windows**: `powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1` makes `target\release\LoFloccus-<version>-Win-x64.zip`. Add `-Arch arm64` for ARM, or `-Arch all` for both. ARM needs `rustup target add aarch64-pc-windows-msvc` and the "MSVC ARM64 build tools" from the Visual Studio Installer
- **macOS**: `sh packaging/macos/make-app.sh` makes `target/release/LoFloccus.app` and `target/release/LoFloccus-<version>-macOS.zip`
- **Linux**: after building, `sh packaging/linux/install.sh` installs it, with its menu entry and icons, for the current user

To run the tests: `cargo test`

All icons are generated from `assets/icon.svg`. To regenerate them: `cargo run --release --manifest-path tools/icons/Cargo.toml`
