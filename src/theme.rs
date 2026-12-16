use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme,
    ThemePreference, Vec2, Visuals,
};
use serde::{Deserialize, Serialize};

/// Colores de la interfaz para un tema.
pub struct Palette {
    pub accent: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub weak: Color32,
    pub sidebar_bg: Color32,
    pub list_bg: Color32,
    pub editor_bg: Color32,
    pub window_bg: Color32,
    pub field_bg: Color32,
    pub select_bg: Color32,
    pub hover_bg: Color32,
    pub text_selection: Color32,
    pub border: Color32,
    pub error: Color32,
}

pub const LIGHT: Palette = Palette {
    accent: Color32::from_rgb(0xD9, 0x96, 0x0B),
    text: Color32::from_rgb(0x1F, 0x1F, 0x1F),
    text_secondary: Color32::from_rgb(0x4A, 0x4A, 0x4A),
    weak: Color32::from_rgb(0x8A, 0x87, 0x80),
    sidebar_bg: Color32::from_rgb(0xF2, 0xF0, 0xEB),
    list_bg: Color32::from_rgb(0xFA, 0xF9, 0xF6),
    editor_bg: Color32::from_rgb(0xFF, 0xFE, 0xFB),
    window_bg: Color32::WHITE,
    field_bg: Color32::from_rgb(0xEC, 0xEA, 0xE4),
    select_bg: Color32::from_rgb(0xF7, 0xDF, 0xA4),
    hover_bg: Color32::from_rgb(0xEA, 0xE6, 0xDD),
    text_selection: Color32::from_rgb(0xF9, 0xE3, 0xAE),
    border: Color32::from_rgb(0xE3, 0xE0, 0xD8),
    error: Color32::from_rgb(0xB3, 0x26, 0x1E),
};

pub const DARK: Palette = Palette {
    accent: Color32::from_rgb(0xF0, 0xB1, 0x3C),
    text: Color32::from_rgb(0xEC, 0xEA, 0xE6),
    text_secondary: Color32::from_rgb(0xC4, 0xC1, 0xBA),
    weak: Color32::from_rgb(0x8F, 0x8B, 0x84),
    sidebar_bg: Color32::from_rgb(0x1C, 0x1B, 0x1A),
    list_bg: Color32::from_rgb(0x22, 0x21, 0x1F),
    editor_bg: Color32::from_rgb(0x27, 0x26, 0x24),
    window_bg: Color32::from_rgb(0x2E, 0x2D, 0x2A),
    field_bg: Color32::from_rgb(0x34, 0x32, 0x2F),
    select_bg: Color32::from_rgb(0x5C, 0x47, 0x17),
    hover_bg: Color32::from_rgb(0x33, 0x31, 0x2E),
    text_selection: Color32::from_rgb(0x6B, 0x52, 0x1C),
    border: Color32::from_rgb(0x3A, 0x38, 0x35),
    error: Color32::from_rgb(0xFF, 0x7A, 0x6E),
};

pub fn of(ui: &egui::Ui) -> &'static Palette {
    palette(ui.visuals().dark_mode)
}

pub fn of_ctx(ctx: &egui::Context) -> &'static Palette {
    palette(ctx.style().visuals.dark_mode)
}

fn palette(dark: bool) -> &'static Palette {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

/// Preferencia de tema guardada con las notas.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "Igual que el sistema",
            ThemeMode::Light => "Claro",
            ThemeMode::Dark => "Oscuro",
        }
    }
}

const BOLD_FAMILY: &str = "bold";

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD_FAMILY.into()))
}

/// Configura fuentes y los estilos de ambos temas.
pub fn install(ctx: &egui::Context) {
    setup_fonts(ctx);
    for (theme, pal, base) in [
        (Theme::Light, &LIGHT, Visuals::light()),
        (Theme::Dark, &DARK, Visuals::dark()),
    ] {
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = Vec2::new(8.0, 6.0);
            s.spacing.button_padding = Vec2::new(8.0, 4.0);
            s.text_styles.insert(TextStyle::Body, regular(14.0));
            s.text_styles.insert(TextStyle::Button, regular(14.0));
            s.visuals = visuals(pal, base);
        });
    }
}

pub fn set_mode(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_theme(match mode {
        ThemeMode::System => ThemePreference::System,
        ThemeMode::Light => ThemePreference::Light,
        ThemeMode::Dark => ThemePreference::Dark,
    });
}

fn visuals(p: &Palette, mut v: Visuals) -> Visuals {
    v.panel_fill = p.editor_bg;
    v.window_fill = p.window_bg;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.extreme_bg_color = p.field_bg;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.text_selection;
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.accent);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    // Botones planos que se resaltan al pasar el ratón.
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = p.field_bg;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    v.widgets.hovered.weak_bg_fill = p.hover_bg;
    v.widgets.hovered.bg_fill = p.hover_bg;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.active.weak_bg_fill = p.select_bg;
    v.widgets.active.bg_fill = p.select_bg;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.open.weak_bg_fill = p.hover_bg;
    v
}

/// Usa Segoe UI si está disponible (Windows); si no, las fuentes por defecto de egui.
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let read = |p: &str| std::fs::read(p).ok();

    if let Some(bytes) = read("C:/Windows/Fonts/segoeui.ttf") {
        fonts
            .font_data
            .insert("ui".into(), FontData::from_owned(bytes));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "ui".into());
    }

    let mut bold_family = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(bytes) = read("C:/Windows/Fonts/segoeuib.ttf") {
        fonts
            .font_data
            .insert("ui_bold".into(), FontData::from_owned(bytes));
        bold_family.insert(0, "ui_bold".into());
    }
    fonts
        .families
        .insert(FontFamily::Name(BOLD_FAMILY.into()), bold_family);

    ctx.set_fonts(fonts);
}
