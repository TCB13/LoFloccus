//! The window, run without a screen.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use lofloccus::ui::{self, Action, ViewModel};

struct State {
    view: ViewModel,
    actions: Vec<Action>,
    logo: ui::Logo,
}

const ICON: &[u8] = include_bytes!("../assets/icon-256.png");

fn view() -> ViewModel {
    ViewModel {
        sync_path: "C:/Bookmarks".into(),
        server_text: "http://127.0.0.1:52491".into(),
        server_tooltip: "LoFloccus server is running at:\nhttp://127.0.0.1:52491".into(),
        username: "floccus".into(),
        password: "fpass-338982".into(),
        portable_available: true,
        ..ViewModel::default()
    }
}

fn harness(view: ViewModel) -> Harness<'static, State> {
    let state = State {
        view,
        actions: Vec::new(),
        logo: ui::Logo::new(ICON).unwrap(),
    };
    let mut installed = false;
    let mut harness = Harness::builder()
        .with_size(ui::WINDOW_SIZE)
        .build_ui_state(
            move |ui, state: &mut State| {
                if !installed {
                    installed = true;
                    ui::install(ui.ctx());
                }
                let logo = state.logo.texture(ui.ctx());
                let actions = ui::show(ui, &state.view, Some(logo));
                state.actions.extend(actions);
            },
            state,
        );
    // Fonts and style take effect from the next frame.
    harness.run();
    harness
}

#[test]
fn shows_the_original_text() {
    let harness = harness(view());
    for text in [
        "LoFloccus",
        "Sync Floccus to a Local Folder!",
        "Sync Location:",
        "C:/Bookmarks",
        "Change",
        "Start minimized",
        "Start automatically at login",
        "Close / minimize to system tray or top menu bar",
        "Allow other devices to sync with this instance (dangerous)",
        "Run in portable mode (settings are saved on the app directory)",
        "Connect your Floccus Browser Extension",
        "1. Open Floccus and click \"+ New Account\"",
        "2. Choose \"XBEL file in WebDAV share\" and fill in the following details:",
        "Server:",
        "http://127.0.0.1:52491",
        "Username:",
        "floccus",
        "Password:",
        "fpass-338982",
        "3. Recommended: Set a passphrase for encrypting your bookmarks files!",
    ] {
        harness.get_by_label(text);
    }
}

#[test]
fn controls_report_what_was_clicked() {
    for (label, action) in [
        ("Change", Action::ChangeFolder),
        ("Start minimized", Action::StartMinimized(true)),
        ("Start automatically at login", Action::StartAtLogin(true)),
        (
            "Close / minimize to system tray or top menu bar",
            Action::HideToTray(true),
        ),
        (
            "Allow other devices to sync with this instance (dangerous)",
            Action::SharedNetwork(true),
        ),
        (
            "Run in portable mode (settings are saved on the app directory)",
            Action::Portable(true),
        ),
    ] {
        let mut harness = harness(view());
        harness.get_by_label(label).click();
        harness.run();
        assert_eq!(harness.state().actions, [action], "{label}");
    }
}

#[test]
fn portable_mode_can_be_greyed_out() {
    let mut harness = harness(ViewModel {
        portable_available: false,
        ..view()
    });
    harness
        .get_by_label("Run in portable mode (settings are saved on the app directory)")
        .click();
    harness.run();
    assert!(harness.state().actions.is_empty());
}

#[test]
fn the_logo_follows_the_screen_density() {
    let ctx = egui::Context::default();
    let mut logo = ui::Logo::new(ICON).unwrap();
    for (density, pixels) in [(1.0, 48), (1.5, 72), (2.0, 96), (3.0, 144)] {
        ctx.set_pixels_per_point(density);
        // The new density applies from the next frame.
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        // Nothing paints these textures.
        output.textures_delta.clear();
        assert_eq!(
            logo.texture(&ctx).resolution(),
            [pixels, pixels],
            "{density}"
        );
    }
}

/// Writes a picture of the window to the path in `LOFLOCCUS_SNAPSHOT`, for
/// comparing with the Qt app by eye.
#[test]
fn snapshot() {
    let Ok(path) = std::env::var("LOFLOCCUS_SNAPSHOT") else {
        return;
    };
    let mut harness = harness(view());
    harness.render().unwrap().save(path).unwrap();
}
