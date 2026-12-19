use crate::theme;
use eframe::egui::{self, Color32, Response, RichText, Ui};

pub mod glyph {
    pub const REMOVE: &str = "\u{e15b}";
    pub const MAXIMIZE: &str = "\u{e835}";
    pub const CLOSE: &str = "\u{e5cd}";
    pub const PERSON: &str = "\u{f0d3}";
    pub const PAUSE_CIRCLE: &str = "\u{e1a2}";
    pub const PLAY: &str = "\u{e037}";
    pub const TUNE: &str = "\u{e429}";
    pub const GLOBE: &str = "\u{e64c}";
    pub const FIND_IN_PAGE: &str = "\u{e880}";
    pub const MEMORY: &str = "\u{e322}";
    pub const TERMINAL: &str = "\u{eb8e}";
    pub const CLOUD_SYNC: &str = "\u{eb5a}";
    pub const VIEW_COMPACT: &str = "\u{e42b}";
    pub const SHIELD_HEART: &str = "\u{e78f}";
    pub const SHOW_CHART: &str = "\u{e6e1}";
    pub const ALARM: &str = "\u{e858}";
    pub const HOURGLASS: &str = "\u{ea5b}";
    pub const INFO: &str = "\u{e88e}";
    pub const SEARCH: &str = "\u{ef7a}";
    pub const REFRESH: &str = "\u{e5d5}";
    pub const CANCEL: &str = "\u{e888}";
    pub const DOWNLOAD: &str = "\u{f090}";
    pub const ARROW_FORWARD: &str = "\u{e5c8}";
    pub const CHEVRON_RIGHT: &str = "\u{e5cc}";
}

pub fn text(glyph: &'static str, size: f32, color: Color32) -> RichText {
    RichText::new(glyph).font(theme::icon(size)).color(color)
}

pub fn label(ui: &mut Ui, glyph: &'static str, size: f32, color: Color32) -> Response {
    ui.add(egui::Label::new(text(glyph, size, color)).selectable(false))
}

pub fn process_glyph(name: &str, category: crate::metrics::Category) -> &'static str {
    match category {
        crate::metrics::Category::Browser => glyph::GLOBE,
        crate::metrics::Category::Search => glyph::FIND_IN_PAGE,
        crate::metrics::Category::System => glyph::TERMINAL,
        crate::metrics::Category::Service => glyph::MEMORY,
        crate::metrics::Category::Developer => glyph::TERMINAL,
        crate::metrics::Category::Virtual => glyph::CLOUD_SYNC,
        crate::metrics::Category::Other => {
            if name.eq_ignore_ascii_case("msedgewebview2.exe") {
                glyph::VIEW_COMPACT
            } else {
                glyph::VIEW_COMPACT
            }
        }
    }
}
