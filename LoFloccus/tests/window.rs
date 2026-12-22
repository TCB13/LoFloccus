//! The window, run without a screen.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use lofloccus::ui::{self, Action, Update, ViewModel};

struct State {
    view: ViewModel,
    actions: Vec<Action>,
    logo: ui::Logo,
    /// The room the window's content took up.
    used: egui::Vec2,
}

/// The harness puts this much empty space around what it runs.
const HARNESS_MARGIN: f32 = 8.0;

const ICON: &[u8] = include_bytes!("../assets/icon-256.png");

fn view() -> ViewModel {
    ViewModel {
        sync_path: "C:/Bookmarks".into(),
        server_text: "http://127.0.0.1:52491".into(),
        server_tooltip: "LoFloccus server is running at:\nhttp://127.0.0.1:52491".into(),
        username: "floccus".into(),
        password: "fpass-338982".into(),
        portable_available: true,
        check_updates: true,
        ..ViewModel::default()
    }
}

fn harness(view: ViewModel) -> Harness<'static, State> {
    harness_in(view, egui::Theme::Dark)
}

/// The window on a system that is in `mode`.
fn harness_in(view: ViewModel, mode: egui::Theme) -> Harness<'static, State> {
    let state = State {
        view,
        actions: Vec::new(),
        logo: ui::Logo::new(ICON).unwrap(),
        used: egui::Vec2::ZERO,
    };
    let mut installed = false;
    let [width, height] = ui::WINDOW_SIZE;
    let mut harness = Harness::builder()
        // So that the window itself is as big as the real one.
        .with_size([width + 2.0 * HARNESS_MARGIN, height + 2.0 * HARNESS_MARGIN])
        .build_ui_state(
            move |ui, state: &mut State| {
                if !installed {
                    installed = true;
                    ui::install(ui.ctx());
                }
                let logo = state.logo.texture(ui.ctx());
                let actions = ui::show(ui, &state.view, Some(logo));
                state.actions.extend(actions);
                state.used = ui.min_rect().size();
            },
            state,
        );
    // What the operating system tells the window, as `winit` would.
    harness.input_mut().system_theme = Some(mode);
    // The style takes effect from the next frame.
    harness.run();
    harness
}

fn is_dark(harness: &Harness<'_, State>) -> bool {
    elegance::Theme::current(&harness.ctx).palette.is_dark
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
        "Check for updates at startup",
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
        // Ticked to begin with.
        ("Check for updates at startup", Action::CheckUpdates(false)),
    ] {
        let mut harness = harness(view());
        harness.get_by_label(label).click();
        harness.run();
        assert_eq!(harness.state().actions, [action], "{label}");
    }
}

#[test]
fn an_update_can_be_started_once() {
    let window = |update| harness(ViewModel { update, ..view() });
    assert!(window(Update::None).query_by_label("Update Now").is_none());

    let mut available = window(Update::Available);
    available.get_by_label("Update Now").click();
    available.run();
    assert_eq!(available.state().actions, [Action::UpdateNow]);

    let mut installing = window(Update::Installing);
    installing.get_by_label("Updating...").click();
    installing.run();
    assert!(installing.state().actions.is_empty());
}

#[test]
fn the_update_button_is_at_the_right_and_moves_nothing() {
    let without = harness(view());
    let with = harness(ViewModel {
        update: Update::Available,
        ..view()
    });
    for label in ["Check for updates at startup", "Password:"] {
        assert_eq!(
            without.get_by_label(label).rect(),
            with.get_by_label(label).rect(),
            "{label}"
        );
    }
    let button = with.get_by_label("Update Now").rect();
    let change = with.get_by_label("Change").rect();
    assert!((button.max.x - change.max.x).abs() < 0.5);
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
fn follows_the_system_in_light_and_dark_mode() {
    for (mode, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        let harness = harness_in(view(), mode);
        assert_eq!(is_dark(&harness), dark, "{mode:?}");
    }
}

#[test]
fn changes_with_the_system_while_it_runs() {
    let mut harness = harness_in(view(), egui::Theme::Light);
    for (mode, dark) in [
        (egui::Theme::Dark, true),
        (egui::Theme::Light, false),
        (egui::Theme::Dark, true),
    ] {
        harness.input_mut().system_theme = Some(mode);
        harness.run();
        assert_eq!(is_dark(&harness), dark, "{mode:?}");
        // Whatever the mode, the window is still there.
        harness.get_by_label("Change");
    }
}

#[test]
fn both_modes_keep_the_same_layout() {
    let place = |mode| {
        let harness = harness_in(view(), mode);
        [
            "Change",
            "Start minimized",
            "Password:",
            "3. Recommended: Set a passphrase for encrypting your bookmarks files!",
        ]
        .map(|label| harness.get_by_label(label).rect())
    };
    assert_eq!(place(egui::Theme::Light), place(egui::Theme::Dark));
}

#[test]
fn everything_fits_in_the_window() {
    let harness = harness(view());
    let [width, height] = ui::WINDOW_SIZE;
    let used = harness.state().used;
    assert!(used.y <= height, "{} points too tall", used.y - height);
    assert!(
        height - used.y < 12.0,
        "{} points of the window are empty",
        height - used.y
    );
    assert!(used.x <= width);

    // The longest lines stay on one line and inside their card.
    let inside = HARNESS_MARGIN + width - 16.0 - 18.0;
    for label in [
        "Allow other devices to sync with this instance (dangerous)",
        "Run in portable mode (settings are saved on the app directory)",
        "2. Choose \"XBEL file in WebDAV share\" and fill in the following details:",
        "3. Recommended: Set a passphrase for encrypting your bookmarks files!",
    ] {
        let line = harness.get_by_label(label).rect();
        assert!(
            line.height() < 24.0,
            "{label}: wraps onto a second line ({} points high)",
            line.height()
        );
        assert!(
            line.max.x < inside,
            "{label}: {} past the card",
            line.max.x - inside
        );
    }
}

#[test]
fn the_change_button_stays_at_the_right_edge() {
    let right_edge = |path: &str| {
        let harness = harness(ViewModel {
            sync_path: path.into(),
            ..view()
        });
        harness.get_by_label("Change").rect().max.x
    };
    // So long that it has to be cut, which makes the button sit at the edge.
    let long = "C:/Users/Someone/Documents/Some/Very/Deep/Folder/Structure/That/Is/Wider/Than/The/Whole/Window/Bookmarks";
    let edge = right_edge(long);
    let [width, _] = ui::WINDOW_SIZE;
    assert!(
        edge < HARNESS_MARGIN + width,
        "the button is outside the window"
    );

    for path in [
        "C:/B",
        "C:/Bookmarks",
        "/home/someone/.config/LoFloccus/Storage",
    ] {
        let moved = right_edge(path) - edge;
        assert!(
            moved.abs() < 0.5,
            "{path}: the button is {moved} points from the right edge"
        );
    }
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

/// Writes `light.png` and `dark.png`, pictures of the window, to the folder
/// in `LOFLOCCUS_SNAPSHOT`, for looking at them.
#[test]
fn snapshot() {
    let Ok(folder) = std::env::var("LOFLOCCUS_SNAPSHOT") else {
        return;
    };
    let folder = std::path::Path::new(&folder);
    std::fs::create_dir_all(folder).unwrap();
    // Some boxes ticked, and the one that can be unavailable.
    let busy = ViewModel {
        start_minimized: true,
        hide_to_tray: true,
        portable_available: false,
        ..view()
    };
    for (name, mode, view) in [
        ("light", egui::Theme::Light, view()),
        ("dark", egui::Theme::Dark, view()),
        ("light-ticked", egui::Theme::Light, busy.clone()),
        ("dark-ticked", egui::Theme::Dark, busy.clone()),
        (
            "light-update",
            egui::Theme::Light,
            ViewModel {
                update: Update::Available,
                ..busy.clone()
            },
        ),
        (
            "dark-update",
            egui::Theme::Dark,
            ViewModel {
                update: Update::Available,
                ..view()
            },
        ),
    ] {
        let mut harness = harness_in(view, mode);
        let picture = harness.render().unwrap();
        picture.save(folder.join(format!("{name}.png"))).unwrap();
    }
}
