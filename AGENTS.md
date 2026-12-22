# AGENTS.md

Read this instead of exploring. Open source files only for the part you're changing. Update this file when a decision or a fact below changes.

## What this is

LoFloccus 1.4.3: a small desktop app serving one local folder over WebDAV, so the Floccus browser extension can sync bookmarks to it. Single Rust binary (egui window + built-in server). Targets Windows (x64, ARM64), macOS, Linux.

It replaced a Qt/C++ UI + Go WebDAV library (1.2.5). The last commit of that app is `a71e5b5` (`git show a71e5b5:LoFloccus/lofloccus.cpp`). The Rust version starts at commit `cbeee53`.

## Rules from the maintainer

- Ask questions before starting when something is unclear.
- Ask before installing anything (or say what to run). Approved so far: the Rust toolchain, crates.io downloads, and font files from their official GitHub repos (DM Sans, Inter).
- Ask before launching the app or automating the GUI on their desktop. Say how many launches; never loop. Don't kill their running copy.
- No web technologies (no Tauri, Electron, webview).
- Keep the 1.2.5 window's buttons, text and behaviour. The look is not the Windows one any more: it uses `egui-elegance` so it suits every OS (see **Look**).
- The README follows the old README's layout and never says the app is a rewrite.
- Release packages: `LoFloccus-1-4-1-<platform>.zip`, dashes not dots (`Win-x64`, `Win-arm64`, `macOS`; Linux is `.tar.gz`, `Linux-x64`).
- GitHub Actions: official `actions/*` steps and the tools preinstalled on the runners only (rustup, gh). No third-party actions.

## Layout

```
AGENTS.md  README.md  LICENSE  .gitignore (the only one)
.github/workflows/          ci.yml (checks) and release.yml (builds all, drafts the release)
LoFloccus/                  the Cargo project; run cargo from here
  Cargo.toml                version lives here (also packaging/macos/Info.plist, by hand)
  .cargo/config.toml        static C runtime on Windows (x64 and ARM64)
  build.rs                  Windows icon and version resource
  src/main.rs, lib.rs       binary = app + tray; everything testable is in the lib
  src/app.rs                startup, window life (hide/restore/quit), message boxes, folder dialog
  src/tray.rs               tray menu ("Open LoFloccus", "Quit"), notifications and their clicks
  src/update.rs             check GitHub for a newer release and install it (self_update)
  src/controller.rs         actions behind the checkboxes, server start/restart
  src/ui.rs                 window 576x673, elegance cards, Inter; ViewModel in, Actions out; Logo
  src/settings.rs           Qt-compatible INI, portable mode, atomic writes
  src/netinfo.rs            LAN addresses and the "Server:" label
  src/platform/             paths, autostart (windows.rs, macos.rs, linux.rs)
  src/server/{mod,auth,guard}.rs   hyper + dav-server; Basic auth; access policy
  tests/server.rs           end to end over loopback
  tests/update.rs           check and install against a fake GitHub on loopback, all three layouts
  tests/window.rs           egui_kittest, off screen
  assets/                   icon.svg is the source; the rest is generated
  assets/fonts/             Inter-Regular.ttf (unmodified) + Inter-OFL.txt
  tools/icons/              icon generator (separate workspace, uses resvg)
  packaging/windows/package.ps1   builds and zips (exe, LICENSE, Inter-OFL.txt); -Arch x64|arm64|all
  packaging/macos/make-app.sh     .app + zip (same licence files in Resources); UNIVERSAL=1 = Apple silicon + Intel
  packaging/linux/package.sh      .tar.gz: program, install.sh, desktop file, icons, licences
  packaging/linux/install.sh      per-user install; finds the program next to itself (archive) or in target/release
  plans/IMPLEMENTATION_PLAN.md    original design notes; partly stale, rarely needed
```

Stack: eframe/egui 0.38 (default features), egui-elegance 0.22 (library name `elegance`), tray-icon 0.28, dav-server 0.12, hyper 1 + tokio, rfd 0.18, self_update 1.4 (ureq; native-tls on Windows and macOS, rustls on Linux). Windows: windows-sys, winreg. macOS: objc2-app-kit, notify-rust. Linux: notify-rust, tray-icon `ksni`.

## Commands

In PowerShell, if `cargo` is missing: `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`.

```
cd LoFloccus
cargo test                                   # 73 tests, no windows, loopback only
cargo test --test update -- --ignored        # installs the published release over a temp file (internet)
cargo clippy --all-targets -- -D warnings    # keep clean
cargo fmt
cargo build --release
cargo run --release --manifest-path tools/icons/Cargo.toml      # regenerate icons
powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1
```

`LOFLOCCUS_SNAPSHOT=<folder> cargo test --test window snapshot` saves pictures of the window (`light`, `dark`, and `-ticked` and `-update` variants) that can be opened with the Read tool, so UI changes can be checked without launching the app.
A release build fails with "Access is denied" while the app is running: ask the maintainer to quit it.

## Behaviour and decisions

**Settings** (`settings.ini`, same as 1.2.5): `%LOCALAPPDATA%\LoFloccus\`, `~/Library/Preferences/LoFloccus/`, `~/.config/LoFloccus/`. Keys: `serveraddr` (127.0.0.1), `serverport` (random 40000-65534), `serverpath`, `serveruser` (`floccus`), `serverpasswd` (`fpass-` + 6 digits), `startatlogin`, `startminimized`, `hidetosystray`, `sharednetwork`, `portablemode`, `checkupdates` (true). Unknown keys are kept. An unreadable file is never overwritten.

**Look** (`ui.rs`): `egui-elegance` cards and widgets, flowing layout (no absolute coordinates). Follows the OS: `ui::install` sets `ThemePreference::System`, and `ui::show` installs `Theme::slate()` (dark) or `Theme::frost()` (light) from `ctx.theme()` every frame, so a change of the OS mode applies live. Unknown OS mode falls back to dark (egui's default). **Font:** Inter Regular (SIL OFL 1.1, static `extras/ttf/Inter-Regular.ttf` from the `rsms/inter` v4.1 release zip, committed unmodified with its licence text), added with `ctx.add_font` at `FontPriority::Highest` in `ui::install`. egui's Ubuntu-Light, Elegance's symbols font and eframe's `system_fonts` (CJK etc.) stay behind it as fallbacks; monospace (credentials) is still egui's Hack. No system UI fonts, so text is identical on every OS and the window size is exact. Elegance has no bold face, so titles differ by size and colour only. Satoshi was asked for and **not used**: its ITF Free Font License forbids redistributing the font files (a public repo counts) and subsetting/converting. DM Sans was tried first and dropped (maintainer: "doesn't look very good"); Inter is the current choice. Inter is wider than Ubuntu-Light or DM Sans: at 540 wide the last instruction wrapped. A different font changes the width and height of the content, so retune `WINDOW_SIZE` (the fit test says by how much).

**Default sync folder:** `~/.config/LoFloccus/Storage` on every OS (Windows too). Only this folder is ever created; a chosen folder that is missing may be an unplugged drive.

**Portable mode:** `lofloccus-settings.ini` next to the program, located from the exe path, never the working directory (1.2.5 bug at Windows login). It wins if present. macOS: next to the `.app`; disabled (greyed, tooltip) under `/Applications` or `~/Applications`.

**Startup errors:** port already in use → our own message ("...most likely because LoFloccus is already running. This copy will now close."), no window or tray, exit. Other problems → window shown even if "Start minimized", message over it.

**Tray:** with "Close / minimize to system tray" on, close and minimise hide the window and notify. "Start minimized" hides to tray, or minimises when tray mode is off. Sync folder and sharing changes restart the server.

**Autostart:** Windows `HKCU\...\Run` value `LoFloccus`; macOS LaunchAgent `com.lofloccus.app.loginitem`; Linux `~/.config/autostart/LoFloccus.desktop`. Rewritten at each start when enabled.

**Updates** (`update.rs`, `app.rs`). Maintainer's choices: checkbox "Check for updates at startup" (on by default), an "Update Now" button at the right of that row only when a newer release exists, no tray menu item, no release signing, macOS notifications left as they are (`notify-rust` default, old Apple API).

- The check asks GitHub's `/releases/latest` (no drafts or pre-releases) once per start, and when the box is ticked. Failures are silent.
- A notification says a release is out. Clicking it on Windows or Linux starts the download at once; on macOS the window's button does it.
- Install: exact version found, download checked against `SHA256SUMS.txt`, program (macOS: whole `.app`) replaced, server stopped, new copy started with `--shown` or `--hidden`. A place that cannot be written, or a Mac program outside an `.app`, gets a message and the download page.
- **It depends on the release:** tags are the bare version, asset names are those of the packaging scripts, `SHA256SUMS.txt` is attached, and the program sits at `LoFloccus.exe` / `LoFloccus.app` / `LoFloccus-<version>-Linux-<arch>/LoFloccus` inside. Changing any of these strands installed copies.
- Releases up to 1.4.1 have no updater; the first one with it has to be downloaded by hand.

**Server security** (`server/guard.rs`; do not weaken). The Go server checked the raw URL incl. query and never checked `Destination`, so any file could be read or overwritten. Now:

- Basic auth, constant-time compare.
- The path and `Destination` are parsed once with dav-server's own parser, judged, and only the re-encoded result is forwarded.
- Query strings are refused.
- Suffix (case-sensitive): `.xbel .xbel.lock .html .html.lock .htm .htm.lock .temp`.
- `/` allows only HEAD, PROPFIND, OPTIONS.
- Refused: non-UTF-8, control chars, `\`; on Windows `:`, trailing dot/space, device names.
- MOVE/COPY need a valid `Destination` on the same host (else 502), never onto itself.
- PUT/DELETE/MOVE/COPY never touch a directory; MKCOL refused; POST/PATCH not offered.
- Symlinks inside the folder are followed (accepted).

Floccus uses GET/PUT/DELETE on `<file>.lock`, `PUT <file>.temp` then MOVE with `Overwrite: T`, PROPFIND depth 0.

## Traps already hit

- A message box opened inside eframe's event handler is **never drawn** (pending repaints keep the thread busy): use `alert_over` (own thread, owned by the window). The folder dialog works in the handler.
- eframe shows the window after the first frame and keeps calling `App::logic` while hidden if a repaint is requested. Starting hidden uses DWM cloaking to avoid a flash.
- Paths are stored with `/`, but the Windows folder dialog rejects them: use `platform::native_path`.
- Turning off eframe's default features silently removed the system clipboard.
- `tray-icon` has no notification API: `Shell_NotifyIconW` on its window, probing icon IDs 1..=32.
- Icons: render every size from the SVG (the old large ones were upscaled bitmaps). Transparent pixels are filled with the blue so resizing leaves no dark rim.
- egui tests: clear `textures_delta` when nothing paints; use `TextureHandle::resolution`, not `size`.
- The root `Ui` copies its style before the app code runs, so after installing a theme `ui::show` calls `ui.set_style(ctx.global_style())`; without it a mode change shows one stale frame.
- egui_kittest wraps the UI in an 8-point margin; tests grow the harness by 16 so the UI area is the real window size. Simulate the OS mode with `harness.input_mut().system_theme`.
- Changing `WINDOW_SIZE`: the `everything_fits_in_the_window` test fails if the content no longer fits, leaves 12+ points empty, or one of the long lines wraps (a wrapped label still fits the window, so check line heights).

- `self_update`'s `Update::is_update_available` reads the whole release list, pre-releases included; `check` calls `get_latest_release` instead.
- `self_update`'s `rustls` feature builds aws-lc (C), so it is on for Linux only.
- `tray-icon` does not report clicks on balloons: `tray.rs` subclasses its window and acts on `NIN_BALLOONUSERCLICK` only while the last balloon shown is the update one.

## Testing the real app (only with permission)

- Use a copy of the exe in a temp folder with its own `lofloccus-settings.ini`, so real settings are untouched (`startatlogin=false`).
- To simulate a taken port, hold it with a small `TcpListener` script instead of a second app.
- Posted mouse messages don't reach egui; press buttons through UI Automation (`InvokePattern`).

## Not verified / open

- macOS and Linux: the code compiles and the tests pass in CI (maintainer: all four `ci.yml` jobs passed, 2026-12-20; Windows x64, Windows ARM64, macOS arm64, Fedora). The app itself has never been run on a Mac or a Linux desktop.
- `release.yml` ran for the tag `1.4.0` and worked (maintainer, 2026-12-20): the draft release holds plain files, no zip inside a zip. The "Artifacts" download on the run's page is still wrapped in a zip by GitHub (a `Win-x64.zip` holding the real zip); that is normal and only the run page, so no change was made (`archive: false` on `upload-artifact` v7 would remove it). Still untested: the packages on a real Mac (the Intel half of the universal app is cross-compiled and never run) and on a Fedora desktop. Action versions (`checkout` v7, `upload-artifact` v7, `download-artifact` v8) were read from the actions' release pages.
- Releasing: set the version (Cargo.toml, Info.plist), push, then `git tag X.Y.Z && git push origin X.Y.Z` (the tag is just the number, no `v`; only tags like `1.4.0` start the release). The tag must match the version or the run stops. The release is created as a **draft** with a `SHA256SUMS.txt`; publish it by hand. "Run workflow" on the Release page only builds (packages appear as artifacts).
- Windows ARM64: built and tested only by the `windows-11-arm` runner (CI), never run by hand. The runner image has Rust 1.92, older than `rust-version`, so every job runs `rustup toolchain install stable`. Building it locally would need `rustup target add aarch64-pc-windows-msvc` and the VS "MSVC ARM64 build tools".
- Linux builds in a `fedora:latest` container, so the binary needs a glibc as new as Fedora's. GNOME shows no tray icons without the AppIndicator extension, so "hide to tray" can leave no way to reopen the window there.
- The elegance look and the dark/light switch are checked in off-screen renders and tests only, not yet in the running app on any OS (Linux's detection of the OS mode depends on winit/desktop portal).
- Not seen in the running app: tray notification, autostart/shared-network/portable checkboxes, the port-taken message, Ctrl+C copy, new icons in taskbar and tray.
- Updating: the check, download and install were run against the real 1.4.1 release on Windows x64 (into a temp file). Not seen in the running app: the button, the notification and its click, the restart. Linux's notification click and the Linux/macOS updates have only been compiled (CI) and tested with fake packages on Windows.
- No real Floccus sync and no second machine yet. The exe is unsigned (SmartScreen warning).
- Once, "Open LoFloccus" from the tray failed to restore the window; never reproduced, cause unknown.
- README shows a macOS badge and links the releases page; releases now come from the Release workflow (1.4.0 was the first, 1.4.1 fixes the "Change" button position).
