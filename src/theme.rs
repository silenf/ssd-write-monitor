use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Stroke, TextStyle, Visuals,
};
use std::sync::Arc;

pub mod backdrop;

#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    /// Sidebar and top chrome.
    pub header: Color32,
    pub card: Color32,
    pub recessed: Color32,
    pub container: Color32,
    pub high: Color32,
    pub highest: Color32,
    pub border: Color32,
    pub outline: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub primary: Color32,
    pub secondary: Color32,
    pub tertiary: Color32,
    pub error: Color32,
    pub primary_ink: Color32,
    pub sidebar: Color32,
    pub nav_active: Color32,
    pub sage: Color32,
    pub blue: Color32,
    pub crimson: Color32,
    pub amber: Color32,
    pub warning: Color32,
    /// Luminous chartreuse used for the live write trace.
    pub chart_line: Color32,
}

pub const P: Palette = Palette {
    canvas: Color32::from_rgb(0x00, 0x07, 0x0f),
    header: Color32::from_rgb(0x09, 0x0e, 0x14),
    card: Color32::from_rgb(0x0b, 0x12, 0x1a),
    recessed: Color32::from_rgb(0x0a, 0x10, 0x18),
    container: Color32::from_rgb(0x13, 0x1a, 0x22),
    high: Color32::from_rgb(0x1a, 0x21, 0x2b),
    highest: Color32::from_rgb(0x32, 0x39, 0x43),
    border: Color32::from_rgb(0x29, 0x31, 0x3a),
    outline: Color32::from_rgb(0x8c, 0x91, 0x98),
    text: Color32::from_rgb(0xf6, 0xf7, 0xf8),
    muted: Color32::from_rgb(0xa5, 0xaa, 0xb0),
    faint: Color32::from_rgb(0x8a, 0x90, 0x99),
    primary: Color32::from_rgb(0xdf, 0x73, 0x37),
    secondary: Color32::from_rgb(0x4e, 0x8d, 0x66),
    tertiary: Color32::from_rgb(0x4a, 0x72, 0x98),
    error: Color32::from_rgb(0x9e, 0x47, 0x47),
    primary_ink: Color32::from_rgb(0x1c, 0x0f, 0x05),
    sidebar: Color32::from_rgb(0x09, 0x10, 0x17),
    nav_active: Color32::from_rgb(0x24, 0x25, 0x27),
    sage: Color32::from_rgb(0x9e, 0xbf, 0x6c),
    blue: Color32::from_rgb(0x7b, 0xac, 0xe4),
    crimson: Color32::from_rgb(0xe1, 0x8d, 0x9d),
    amber: Color32::from_rgb(0xe5, 0x71, 0x32),
    warning: Color32::from_rgb(0xd9, 0xa4, 0x41),
    chart_line: Color32::from_rgb(0x86, 0x9e, 0x58),
};

pub fn alpha(color: Color32, a: u8) -> Color32 {
    // egui 0.31 blends vertex colors in gamma space. Premultiply there too:
    // a 4% white reflection should add at most 10 sRGB levels.
    let scale = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(scale(color.r()), scale(color.g()), scale(color.b()), a)
}

/// A cool off-white mixed with a semantic color, useful for text on tinted pills.
pub fn tint(color: Color32, amount: f32) -> Color32 {
    let a = amount.clamp(0.0, 1.0);
    let mix = |c: u8, t: u8| (c as f32 * (1.0 - a) + t as f32 * a) as u8;
    Color32::from_rgb(
        mix(P.text.r(), color.r()),
        mix(P.text.g(), color.g()),
        mix(P.text.b(), color.b()),
    )
}

fn family(name: &'static str) -> FontFamily {
    FontFamily::Name(Arc::from(name))
}

pub fn ui(size: f32) -> FontId {
    FontId::new(size, family("inter-regular"))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, family("inter-medium"))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, family("inter-semibold"))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, family("inter-bold"))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn icon(size: f32) -> FontId {
    FontId::new(size, family("icons"))
}

/// Allow more breathing room on taller windows while keeping type sizes stable.
pub fn vertical(ui: &egui::Ui, compact: f32, normal: f32, roomy: f32) -> f32 {
    let height = ui.ctx().screen_rect().height();
    if height < 900.0 {
        egui::remap_clamp(height, 720.0..=900.0, compact..=normal)
    } else {
        egui::remap_clamp(height, 900.0..=1024.0, normal..=roomy)
    }
    .round()
}

pub fn glass_frame() -> Frame {
    Frame::new()
        .fill(alpha(P.card, 140))
        .stroke(Stroke::new(1.0_f32, alpha(Color32::WHITE, 17)))
        .corner_radius(CornerRadius::same(9))
        .shadow(egui::epaint::Shadow {
            offset: [0, 7],
            blur: 22,
            spread: 0,
            color: Color32::from_black_alpha(42),
        })
}

pub fn card_frame() -> Frame {
    glass_frame().inner_margin(Margin::same(16))
}

pub fn sub_frame() -> Frame {
    glass_frame()
        .fill(alpha(P.card, 212))
        .stroke(Stroke::new(0.8_f32, alpha(Color32::WHITE, 8)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
}

pub fn popup_frame() -> Frame {
    Frame::new()
        .fill(alpha(P.container, 249))
        .stroke(Stroke::new(1.0_f32, alpha(Color32::WHITE, 24)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
        .shadow(egui::epaint::Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(160),
        })
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = P.canvas;
    visuals.window_fill = P.card;
    visuals.extreme_bg_color = P.recessed;
    visuals.faint_bg_color = P.card;
    visuals.code_bg_color = P.recessed;
    visuals.selection.bg_fill = alpha(P.primary, 55);
    visuals.selection.stroke = Stroke::new(1.0_f32, P.primary);
    visuals.hyperlink_color = P.primary;
    visuals.warn_fg_color = P.warning;
    visuals.error_fg_color = P.crimson;
    visuals.window_stroke = Stroke::new(1.0_f32, P.border);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.widgets.noninteractive.bg_fill = P.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, P.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, P.muted);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.bg_fill = P.container;
    visuals.widgets.inactive.weak_bg_fill = P.container;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, P.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, P.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = P.high;
    visuals.widgets.hovered.weak_bg_fill = P.high;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, P.highest);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, P.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = P.highest;
    visuals.widgets.active.weak_bg_fill = P.highest;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, P.primary);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, P.text);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.open.bg_fill = P.high;
    visuals.widgets.open.weak_bg_fill = P.high;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, P.highest);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(TextStyle::Heading, semibold(18.0));
    style.text_styles.insert(TextStyle::Body, ui(13.0));
    style.text_styles.insert(TextStyle::Button, medium(12.0));
    style.text_styles.insert(TextStyle::Small, ui(11.0));
    style.text_styles.insert(TextStyle::Monospace, mono(12.0));
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size = egui::vec2(30.0, 30.0);
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    ctx.set_style(style);

    install_fonts(ctx);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let data: [(&str, &'static [u8]); 6] = [
        (
            "inter-regular",
            include_bytes!("../assets/Inter-Regular.ttf"),
        ),
        ("inter-medium", include_bytes!("../assets/Inter-Medium.ttf")),
        (
            "inter-semibold",
            include_bytes!("../assets/Inter-SemiBold.ttf"),
        ),
        ("inter-bold", include_bytes!("../assets/Inter-Bold.ttf")),
        ("jetbrains", include_bytes!("../assets/JetBrainsMono.ttf")),
        (
            "icons",
            include_bytes!("../assets/MaterialSymbolsSubset.ttf"),
        ),
    ];
    for (name, bytes) in data {
        fonts
            .font_data
            .insert(name.to_owned(), FontData::from_static(bytes).into());
    }

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter-regular".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains".to_owned());

    fonts.families.insert(
        family("inter-regular"),
        vec!["inter-regular".to_owned(), "jetbrains".to_owned()],
    );
    fonts.families.insert(
        family("inter-medium"),
        vec!["inter-medium".to_owned(), "inter-regular".to_owned()],
    );
    fonts.families.insert(
        family("inter-semibold"),
        vec![
            "inter-semibold".to_owned(),
            "inter-medium".to_owned(),
            "inter-regular".to_owned(),
        ],
    );
    fonts.families.insert(
        family("inter-bold"),
        vec![
            "inter-bold".to_owned(),
            "inter-semibold".to_owned(),
            "inter-regular".to_owned(),
        ],
    );
    fonts
        .families
        .insert(family("icons"), vec!["icons".to_owned()]);

    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faint_glass_reflections_keep_their_srgb_opacity() {
        assert_eq!(alpha(Color32::WHITE, 10).to_array(), [10, 10, 10, 10]);
        assert_eq!(alpha(P.primary, 0), Color32::TRANSPARENT);
        assert_eq!(alpha(P.primary, 255), P.primary);
    }
}
