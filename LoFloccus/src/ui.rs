//! The window: `egui-elegance` cards and controls, in the light or dark theme
//! that matches the system.

use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
use egui::{
    Align, CornerRadius, FontData, FontFamily, FontId, Frame, Grid, Label, Layout, Margin, Rect,
    RichText, Sense, Stroke, TextureHandle, Ui, pos2, vec2,
};
use elegance::{Button, ButtonSize, Card, Checkbox, Theme, Tooltip};

pub const WINDOW_SIZE: [f32; 2] = [576.0, 673.0];

/// Space between the window's edge and the content.
const MARGIN: i8 = 16;
const TITLE: f32 = 28.0;
const SLOGAN: f32 = 15.0;
/// Gap between the logo and the name beside it.
const LOGO_GAP: f32 = 12.0;
const CHANGE_WIDTH: f32 = 84.0;
/// Height of the row with the update setting and its button.
const UPDATE_ROW: f32 = 24.0;

const PORTABLE_UNAVAILABLE: &str = "Not available when LoFloccus is installed in Applications";

/// Everything the window shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewModel {
    pub sync_path: String,
    pub server_text: String,
    pub server_tooltip: String,
    pub username: String,
    pub password: String,
    pub start_minimized: bool,
    pub start_at_login: bool,
    pub hide_to_tray: bool,
    pub shared_network: bool,
    pub portable: bool,
    pub portable_available: bool,
    pub check_updates: bool,
    pub update: Update,
}

/// What is known about a newer release.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Update {
    #[default]
    None,
    Available,
    Installing,
}

/// Something the user did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ChangeFolder,
    StartMinimized(bool),
    StartAtLogin(bool),
    HideToTray(bool),
    SharedNetwork(bool),
    Portable(bool),
    CheckUpdates(bool),
    UpdateNow,
}

/// Inter, under the SIL Open Font Licence (`assets/fonts/Inter-OFL.txt`).
const INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");

/// The text font, then, for what it lacks (CJK, Arabic, symbols, and so on),
/// egui's own fonts and the ones found on the system.
fn install_font(ctx: &egui::Context) {
    ctx.add_font(FontInsert::new(
        "Inter",
        FontData::from_static(INTER),
        vec![InsertFontFamily {
            family: FontFamily::Proportional,
            priority: FontPriority::Highest,
        }],
    ));
}

/// Sets the font, and makes the window follow the system's light or dark mode.
pub fn install(ctx: &egui::Context) {
    install_font(ctx);
    ctx.set_theme(egui::ThemePreference::System);
    follow_system(ctx);
}

/// The paired light and dark themes share their shapes, so switching moves
/// nothing.
fn theme_for(mode: egui::Theme) -> Theme {
    match mode {
        egui::Theme::Dark => Theme::slate(),
        egui::Theme::Light => Theme::frost(),
    }
}

/// Installs the theme for the mode the system is in now. Costs nothing when it
/// has not changed.
fn follow_system(ctx: &egui::Context) {
    theme_for(ctx.theme()).install(ctx);
}

/// A section title: as in a card's heading.
fn heading(theme: &Theme, text: &str) -> RichText {
    RichText::new(text)
        .size(theme.typography.heading)
        .color(theme.palette.text_muted)
        .strong()
}

/// Draws the window and returns what was clicked.
pub fn show(ui: &mut Ui, view: &ViewModel, logo: Option<&TextureHandle>) -> Vec<Action> {
    follow_system(ui.ctx());
    // This `Ui` took its style before the theme could change.
    ui.set_style(ui.ctx().global_style());
    let theme = Theme::current(ui.ctx());
    ui.painter()
        .rect_filled(ui.max_rect(), CornerRadius::ZERO, theme.palette.bg);

    let mut actions = Vec::new();
    Frame::new()
        .inner_margin(Margin::same(MARGIN))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 14.0;
            header(ui, &theme, logo);
            Card::new().show(ui, |ui| settings(ui, &theme, view, &mut actions));
            Card::new()
                .heading("Connect your Floccus Browser Extension")
                .show(ui, |ui| instructions(ui, &theme, view));
        });
    actions
}

/// The logo and name, centred, above the slogan.
fn header(ui: &mut Ui, theme: &Theme, logo: Option<&TextureHandle>) {
    let font = FontId::proportional(TITLE);
    let name = ui
        .painter()
        .layout_no_wrap("LoFloccus".to_owned(), font.clone(), theme.palette.text)
        .size();

    let (band, _) = ui.allocate_exact_size(vec2(ui.available_width(), LOGO_SIZE), Sense::hover());
    let left = band.center().x - (LOGO_SIZE + LOGO_GAP + name.x) / 2.0;
    if let Some(logo) = logo {
        let area = Rect::from_min_size(pos2(left, band.top()), vec2(LOGO_SIZE, LOGO_SIZE));
        ui.put(area, egui::Image::new((logo.id(), area.size())));
    }
    let corner = pos2(left + LOGO_SIZE + LOGO_GAP, band.center().y - name.y / 2.0);
    ui.put(
        Rect::from_min_size(corner, name),
        Label::new(RichText::new("LoFloccus").font(font)).extend(),
    );

    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new("Sync Floccus to a Local Folder!")
                .size(SLOGAN)
                .color(theme.palette.text_muted),
        );
    });
}

/// The folder and what the app does at login, in the tray and on the network.
fn settings(ui: &mut Ui, theme: &Theme, view: &ViewModel, actions: &mut Vec<Action>) {
    ui.set_width(ui.available_width());
    ui.spacing_mut().item_spacing.y = 12.0;

    ui.horizontal(|ui| {
        ui.label(heading(theme, "Sync Location:"));
        // The button is a fixed width, so the folder gets what is left of the row.
        let room = ui.available_width() - CHANGE_WIDTH - ui.spacing().item_spacing.x;
        let strip = vec2(room.max(0.0), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(strip, Layout::left_to_right(Align::Center), |ui| {
            // A strip only takes the room its content uses, so a short path would
            // pull the button towards it. This keeps the button at the right edge.
            ui.set_min_width(strip.x);
            ui.add(Label::new(&view.sync_path).truncate());
        });
        if ui
            .add(Button::new("Change").min_width(CHANGE_WIDTH))
            .clicked()
        {
            actions.push(Action::ChangeFolder);
        }
    });

    ui.separator();

    checkbox(
        ui,
        actions,
        "Start minimized",
        view.start_minimized,
        Action::StartMinimized,
    );
    checkbox(
        ui,
        actions,
        "Start automatically at login",
        view.start_at_login,
        Action::StartAtLogin,
    );
    checkbox(
        ui,
        actions,
        "Close / minimize to system tray or top menu bar",
        view.hide_to_tray,
        Action::HideToTray,
    );
    checkbox(
        ui,
        actions,
        "Allow other devices to sync with this instance (dangerous)",
        view.shared_network,
        Action::SharedNetwork,
    );

    let mut portable = view.portable;
    let widget = Checkbox::new(
        &mut portable,
        "Run in portable mode (settings are saved on the app directory)",
    );
    let response = ui
        .add_enabled(view.portable_available, widget)
        .on_disabled_hover_text(PORTABLE_UNAVAILABLE);
    if response.changed() {
        actions.push(Action::Portable(portable));
    }

    updates(ui, view, actions);
}

/// The update setting, and at the right of it, when there is a newer release,
/// the button that installs it.
fn updates(ui: &mut Ui, view: &ViewModel, actions: &mut Vec<Action>) {
    // As high as the button, so that nothing moves when it appears.
    let row = vec2(ui.available_width(), UPDATE_ROW);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(row);
        checkbox(
            ui,
            actions,
            "Check for updates at startup",
            view.check_updates,
            Action::CheckUpdates,
        );
        let (text, ready) = match view.update {
            Update::None => return,
            Update::Available => ("Update Now", true),
            Update::Installing => ("Updating...", false),
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = Button::new(text)
                .size(ButtonSize::Small)
                .min_width(CHANGE_WIDTH)
                .enabled(ready);
            if ui.add(button).clicked() {
                actions.push(Action::UpdateNow);
            }
        });
    });
}

/// What to type into Floccus, with the details to copy.
fn instructions(ui: &mut Ui, theme: &Theme, view: &ViewModel) {
    ui.set_width(ui.available_width());
    ui.spacing_mut().item_spacing.y = 10.0;

    ui.label("1. Open Floccus and click \"+ New Account\"");
    ui.label("2. Choose \"XBEL file in WebDAV share\" and fill in the following details:");

    // Set apart like the fields they are typed into.
    let palette = &theme.palette;
    Frame::new()
        .fill(palette.input_bg)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(theme.control_radius as u8))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            Grid::new("credentials")
                .num_columns(2)
                .spacing([18.0, 8.0])
                .show(ui, |ui| {
                    for (name, value, tooltip) in [
                        ("Server:", &view.server_text, Some(&view.server_tooltip)),
                        ("Username:", &view.username, None),
                        ("Password:", &view.password, None),
                    ] {
                        ui.label(theme.muted_text(name));
                        let value = Label::new(RichText::new(value).monospace())
                            .selectable(true)
                            .truncate();
                        let response = ui.add(value);
                        if let Some(tooltip) = tooltip {
                            Tooltip::new(tooltip.as_str()).width(320.0).show(&response);
                        }
                        ui.end_row();
                    }
                });
        });

    ui.label("3. Recommended: Set a passphrase for encrypting your bookmarks files!");
}

fn checkbox(
    ui: &mut Ui,
    actions: &mut Vec<Action>,
    text: &str,
    value: bool,
    action: fn(bool) -> Action,
) {
    let mut on = value;
    if ui.add(Checkbox::new(&mut on, text)).changed() {
        actions.push(action(on));
    }
}

/// Width and height of the logo, in points.
const LOGO_SIZE: f32 = 48.0;

/// The logo, resampled to the screen's pixel density so that it stays sharp.
pub struct Logo {
    source: image::RgbaImage,
    texture: Option<TextureHandle>,
}

impl Logo {
    /// `png` is a large square picture of the logo.
    pub fn new(png: &[u8]) -> Result<Self, image::ImageError> {
        Ok(Self {
            source: image::load_from_memory(png)?.into_rgba8(),
            texture: None,
        })
    }

    pub fn texture(&mut self, ctx: &egui::Context) -> &TextureHandle {
        let pixels = (LOGO_SIZE * ctx.pixels_per_point()).round() as u32;
        // Made again when the window moves to a screen with another density.
        let current = self
            .texture
            .take()
            .filter(|texture| texture.resolution()[0] == pixels as usize);
        let texture = current.unwrap_or_else(|| {
            let filter = image::imageops::FilterType::Lanczos3;
            let scaled = image::imageops::resize(&self.source, pixels, pixels, filter);
            let size = [pixels as usize; 2];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, scaled.as_raw());
            ctx.load_texture("logo", image, egui::TextureOptions::LINEAR)
        });
        self.texture.insert(texture)
    }
}
