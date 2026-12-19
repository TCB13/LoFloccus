//! The window: a fixed layout, each part placed at its own coordinates.

use std::sync::Arc;

use egui::{
    Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Label,
    Layout, Rect, RichText, Stroke, TextureHandle, Theme, Ui, UiBuilder, pos2, vec2,
};

pub const WINDOW_SIZE: [f32; 2] = [462.0, 474.0];

const BODY: f32 = 12.0;
const SUBTITLE: f32 = 13.5;
const TITLE: f32 = 23.0;
const BOLD: &str = "bold";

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
}

/// Fonts and the light, square look of the desktop original.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(Theme::Light);
    ctx.style_mut_of(Theme::Light, |style| {
        style.spacing.icon_width = 13.0;
        style.spacing.icon_width_inner = 8.0;
        style.spacing.icon_spacing = 4.0;
        style.spacing.interact_size.y = 18.0;
        style.spacing.button_padding = vec2(6.0, 2.0);
        for font in style.text_styles.values_mut() {
            font.size = BODY;
        }

        let visuals = &mut style.visuals;
        visuals.panel_fill = Color32::from_gray(240);
        visuals.override_text_color = Some(Color32::BLACK);
        let widgets = &mut visuals.widgets;
        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
        ] {
            widget.corner_radius = CornerRadius::ZERO;
            widget.expansion = 0.0;
        }
        // `weak_bg_fill` paints buttons, `bg_fill` paints checkbox squares.
        let highlight = Color32::from_rgb(0, 120, 215);
        widgets.inactive.bg_fill = Color32::WHITE;
        widgets.inactive.weak_bg_fill = Color32::from_gray(225);
        widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(90));
        widgets.hovered.bg_fill = Color32::WHITE;
        widgets.hovered.weak_bg_fill = Color32::from_rgb(229, 241, 251);
        widgets.hovered.bg_stroke = Stroke::new(1.0, highlight);
        widgets.active.bg_fill = Color32::from_rgb(204, 228, 247);
        widgets.active.weak_bg_fill = Color32::from_rgb(204, 228, 247);
        widgets.active.bg_stroke = Stroke::new(1.0, highlight);
    });
}

/// Uses the system's UI font where it is in a known place.
fn install_fonts(ctx: &egui::Context) {
    let candidates: &[(&str, &str)] = if cfg!(windows) {
        &[("segoeui.ttf", "segoeuib.ttf")]
    } else if cfg!(target_os = "macos") {
        &[("Arial.ttf", "Arial Bold.ttf")]
    } else {
        &[("DejaVuSans.ttf", "DejaVuSans-Bold.ttf")]
    };
    let folder = if cfg!(windows) {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned());
        format!(r"{windows}\Fonts")
    } else if cfg!(target_os = "macos") {
        "/System/Library/Fonts/Supplemental".to_owned()
    } else {
        "/usr/share/fonts/truetype/dejavu".to_owned()
    };

    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, file: &str| {
        let bytes = std::fs::read(std::path::Path::new(&folder).join(file)).ok()?;
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
        Some(name.to_owned())
    };
    let (regular, bold) = candidates
        .iter()
        .find_map(|(regular, bold)| Some((add("system", regular)?, add("system-bold", bold)?)))
        .unzip();

    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    if let Some(regular) = regular {
        proportional.insert(0, regular);
    }
    let mut heavy = proportional.clone();
    if let Some(bold) = bold {
        heavy.insert(0, bold);
    }
    fonts.families.insert(FontFamily::Name(BOLD.into()), heavy);
    ctx.set_fonts(fonts);
}

fn bold(ui: &Ui, size: f32) -> FontId {
    let family = FontFamily::Name(BOLD.into());
    // Fonts set this frame only exist from the next one.
    let known = ui.fonts(|fonts| fonts.definitions().families.contains_key(&family));
    FontId::new(
        size,
        if known {
            family
        } else {
            FontFamily::Proportional
        },
    )
}

/// Draws the window and returns what was clicked.
pub fn show(ui: &mut Ui, view: &ViewModel, logo: Option<&TextureHandle>) -> Vec<Action> {
    let mut actions = Vec::new();
    let origin = ui.max_rect().min;
    ui.painter()
        .rect_filled(ui.max_rect(), CornerRadius::ZERO, ui.visuals().panel_fill);

    header(ui, logo);
    separator(ui, 98.0);

    let title = bold(ui, BODY);
    row(ui, 20.0, 122.0, 85.0, |ui| {
        ui.label(RichText::new("Sync Location:").font(title.clone()));
    });
    row(ui, 107.0, 122.0, 250.0, |ui| {
        ui.add(Label::new(&view.sync_path).truncate());
    });
    let button = Rect::from_min_size(origin + vec2(365.0, 111.0), vec2(70.0, 22.0));
    if ui.put(button, egui::Button::new("Change")).clicked() {
        actions.push(Action::ChangeFolder);
    }

    checkbox(
        ui,
        &mut actions,
        150.0,
        "Start minimized",
        view.start_minimized,
        Action::StartMinimized,
    );
    checkbox(
        ui,
        &mut actions,
        173.0,
        "Start automatically at login",
        view.start_at_login,
        Action::StartAtLogin,
    );
    checkbox(
        ui,
        &mut actions,
        196.0,
        "Close / minimize to system tray or top menu bar",
        view.hide_to_tray,
        Action::HideToTray,
    );
    checkbox(
        ui,
        &mut actions,
        219.0,
        "Allow other devices to sync with this instance (dangerous)",
        view.shared_network,
        Action::SharedNetwork,
    );
    row(ui, 20.0, 242.0, 421.0, |ui| {
        let mut on = view.portable;
        let widget = egui::Checkbox::new(
            &mut on,
            "Run in portable mode (settings are saved on the app directory)",
        );
        let response = ui
            .add_enabled(view.portable_available, widget)
            .on_disabled_hover_text(PORTABLE_UNAVAILABLE);
        if response.changed() {
            actions.push(Action::Portable(on));
        }
    });

    separator(ui, 268.0);

    row(ui, 20.0, 288.0, 431.0, |ui| {
        ui.label(RichText::new("Connect your Floccus Browser Extension").font(title));
    });
    row(ui, 30.0, 319.0, 421.0, |ui| {
        ui.label("1. Open Floccus and click \"+ New Account\"");
    });
    row(ui, 30.0, 338.0, 421.0, |ui| {
        ui.label("2. Choose \"XBEL file in WebDAV share\" and fill in the following details:");
    });

    for (y, name, value, tooltip) in [
        (
            368.0,
            "Server:",
            &view.server_text,
            Some(&view.server_tooltip),
        ),
        (387.0, "Username:", &view.username, None),
        (406.0, "Password:", &view.password, None),
    ] {
        row(ui, 40.0, y, 70.0, |ui| {
            ui.label(name);
        });
        row(ui, 112.0, y, 340.0, |ui| {
            let response = ui.add(Label::new(value).selectable(true).truncate());
            if let Some(tooltip) = tooltip {
                response.on_hover_text(tooltip);
            }
        });
    }

    row(ui, 30.0, 430.0, 421.0, |ui| {
        ui.label("3. Recommended: Set a passphrase for encrypting your bookmarks files!");
    });

    actions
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

/// The logo and name, centred, above the slogan.
fn header(ui: &mut Ui, logo: Option<&TextureHandle>) {
    let origin = ui.max_rect().min;
    let width = WINDOW_SIZE[0];
    let font = bold(ui, TITLE);
    let name = ui
        .painter()
        .layout_no_wrap("LoFloccus".to_owned(), font.clone(), Color32::BLACK);
    let left = origin.x + (width - (LOGO_SIZE + 10.0 + name.size().x)) / 2.0;
    let middle = origin.y + 35.0;

    if let Some(logo) = logo {
        let corner = pos2(left, middle - LOGO_SIZE / 2.0);
        let area = Rect::from_min_size(corner, vec2(LOGO_SIZE, LOGO_SIZE));
        ui.put(area, egui::Image::new((logo.id(), area.size())));
    }
    let corner = pos2(left + LOGO_SIZE + 10.0, middle - name.size().y / 2.0);
    let area = Rect::from_min_size(corner, name.size());
    ui.put(
        area,
        Label::new(RichText::new("LoFloccus").font(font)).extend(),
    );

    let slogan = "Sync Floccus to a Local Folder!";
    let font = bold(ui, SUBTITLE);
    let size = ui
        .painter()
        .layout_no_wrap(slogan.to_owned(), font.clone(), Color32::BLACK)
        .size();
    let area = Align2::CENTER_CENTER.anchor_size(origin + vec2(width / 2.0, 72.0), size);
    ui.put(area, Label::new(RichText::new(slogan).font(font)).extend());
}

/// A left-aligned strip starting at `x`, centred on `y`.
fn row(ui: &mut Ui, x: f32, y: f32, width: f32, add: impl FnOnce(&mut Ui)) {
    let area = Rect::from_min_size(ui.max_rect().min + vec2(x, y - 10.0), vec2(width, 20.0));
    let builder = UiBuilder::new()
        .max_rect(area)
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(builder, add);
}

fn checkbox(
    ui: &mut Ui,
    actions: &mut Vec<Action>,
    y: f32,
    text: &str,
    value: bool,
    action: fn(bool) -> Action,
) {
    row(ui, 20.0, y, 421.0, |ui| {
        let mut on = value;
        if ui.checkbox(&mut on, text).changed() {
            actions.push(action(on));
        }
    });
}

/// A sunken horizontal line, as `QFrame::HLine`.
fn separator(ui: &Ui, y: f32) {
    let origin = ui.max_rect().min;
    for (offset, shade) in [(0.0, 160), (1.0, 255)] {
        ui.painter().hline(
            (origin.x + 10.0)..=(origin.x + 451.0),
            origin.y + y + offset + 0.5,
            Stroke::new(1.0, Color32::from_gray(shade)),
        );
    }
}
