use crate::theme::{self, alpha, P};
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, Frame, Id, Margin, Mesh, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, TextEdit, TextureHandle, TextureOptions, Ui, Vec2,
};
use eframe::epaint::{tessellator::path, PathShape, PathStroke, Shadow, Vertex, WHITE_UV};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Home,
    Processes,
    Drive,
    Activity,
    Snapshot,
    Export,
    Sliders,
    EyeOff,
    Shield,
    Help,
    Settings,
    Quit,
    Minimize,
    Tray,
    Bell,
    Sidebar,
    Search,
    ArrowRight,
    ChevronDown,
    ChevronRight,
    Play,
    Pause,
    Plus,
    Close,
    Check,
    Download,
    Dots,
    Clock,
    Calendar,
    Info,
    Refresh,
}

fn stroke(color: Color32) -> Stroke {
    Stroke::new(1.35_f32, color)
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, kind: Icon, color: Color32) {
    let r = rect;
    let x = |t: f32| r.left() + r.width() * t;
    let y = |t: f32| r.top() + r.height() * t;
    let p = |tx: f32, ty: f32| Pos2::new(x(tx), y(ty));
    let line = |a: Pos2, b: Pos2| painter.line_segment([a, b], stroke(color));
    match kind {
        Icon::Home => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.14, 0.44),
                    p(0.18, 0.35),
                    p(0.44, 0.15),
                    p(0.50, 0.13),
                    p(0.56, 0.15),
                    p(0.82, 0.35),
                    p(0.86, 0.44),
                    p(0.86, 0.76),
                    p(0.83, 0.83),
                    p(0.76, 0.86),
                    p(0.24, 0.86),
                    p(0.17, 0.83),
                    p(0.14, 0.76),
                ],
                stroke(color),
            ));
            line(p(0.64, 0.52), p(0.64, 0.70));
        }
        Icon::Processes => {
            for row in 0..3 {
                let ty = 0.26 + row as f32 * 0.24;
                painter.circle_filled(p(0.16, ty), 1.6, color);
                line(p(0.36, ty), p(0.86, ty));
            }
        }
        Icon::Drive => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.1, 0.27), p(0.9, 0.73)),
                CornerRadius::same(3),
                stroke(color),
                StrokeKind::Inside,
            );
            painter.circle_filled(p(0.76, 0.5), 1.8, color);
            line(p(0.2, 0.5), p(0.58, 0.5));
        }
        Icon::Activity => {
            painter.add(Shape::line(
                vec![
                    p(0.1, 0.58),
                    p(0.3, 0.58),
                    p(0.41, 0.26),
                    p(0.54, 0.78),
                    p(0.66, 0.46),
                    p(0.78, 0.46),
                    p(0.9, 0.46),
                ],
                stroke(color),
            ));
        }
        Icon::Snapshot => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.12, 0.33), p(0.88, 0.8)),
                CornerRadius::same(3),
                stroke(color),
                StrokeKind::Inside,
            );
            painter.add(Shape::line(
                vec![p(0.36, 0.33), p(0.42, 0.2), p(0.58, 0.2), p(0.64, 0.33)],
                stroke(color),
            ));
            painter.circle_stroke(p(0.5, 0.55), r.width() * 0.13, stroke(color));
        }
        Icon::Export => {
            line(p(0.5, 0.14), p(0.5, 0.62));
            painter.add(Shape::line(
                vec![p(0.32, 0.46), p(0.5, 0.64), p(0.68, 0.46)],
                stroke(color),
            ));
            painter.add(Shape::line(
                vec![p(0.14, 0.64), p(0.14, 0.86), p(0.86, 0.86), p(0.86, 0.64)],
                stroke(color),
            ));
        }
        Icon::Sliders => {
            for (row, knob) in [(0.25f32, 0.62f32), (0.5, 0.38), (0.75, 0.56)] {
                line(p(0.12, row), p(0.88, row));
                painter.circle_filled(p(knob, row), 2.2, color);
            }
        }
        Icon::EyeOff => {
            painter.add(Shape::line(
                vec![p(0.12, 0.5), p(0.3, 0.31), p(0.58, 0.28), p(0.88, 0.5)],
                stroke(color),
            ));
            painter.add(Shape::line(
                vec![p(0.12, 0.5), p(0.3, 0.69), p(0.58, 0.72), p(0.88, 0.5)],
                stroke(color),
            ));
            line(p(0.22, 0.8), p(0.78, 0.2));
        }
        Icon::Shield => {
            painter.add(Shape::line(
                vec![
                    p(0.5, 0.1),
                    p(0.84, 0.24),
                    p(0.8, 0.56),
                    p(0.5, 0.9),
                    p(0.2, 0.56),
                    p(0.16, 0.24),
                    p(0.5, 0.1),
                ],
                stroke(color),
            ));
            painter.add(Shape::line(
                vec![p(0.34, 0.5), p(0.46, 0.62), p(0.68, 0.38)],
                stroke(color),
            ));
        }
        Icon::Help => {
            painter.circle_stroke(r.center(), r.width() * 0.38, stroke(color));
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                "?",
                theme::medium(r.width() * 0.62),
                color,
            );
        }
        Icon::Settings => {
            painter.circle_stroke(r.center(), r.width() * 0.14, stroke(color));
            let teeth = (0..32)
                .map(|i| {
                    let angle = (i as f32 - 0.5) * std::f32::consts::TAU / 32.0;
                    let radius = if i % 4 < 2 { 0.42 } else { 0.33 };
                    r.center() + Vec2::angled(angle) * radius * r.width()
                })
                .collect();
            painter.add(Shape::closed_line(teeth, stroke(color)));
        }
        Icon::Minimize => {
            painter.rect_stroke(r.shrink(2.5), 3, stroke(color), StrokeKind::Inside);
            line(p(0.32, 0.65), p(0.68, 0.65));
        }
        Icon::Tray => {
            line(p(0.5, 0.1), p(0.5, 0.6));
            painter.add(Shape::line(
                vec![p(0.3, 0.4), p(0.5, 0.6), p(0.7, 0.4)],
                stroke(color),
            ));
            painter.add(Shape::line(
                vec![
                    p(0.12, 0.6),
                    p(0.12, 0.82),
                    p(0.18, 0.87),
                    p(0.82, 0.87),
                    p(0.88, 0.82),
                    p(0.88, 0.6),
                ],
                stroke(color),
            ));
        }
        Icon::Quit => {
            painter.add(Shape::line(
                vec![p(0.38, 0.16), p(0.14, 0.16), p(0.14, 0.84), p(0.38, 0.84)],
                stroke(color),
            ));
            line(p(0.42, 0.5), p(0.88, 0.5));
            painter.add(Shape::line(
                vec![p(0.71, 0.33), p(0.88, 0.5), p(0.71, 0.67)],
                stroke(color),
            ));
        }
        Icon::Bell => {
            painter.add(Shape::line(
                vec![
                    p(0.22, 0.7),
                    p(0.28, 0.6),
                    p(0.28, 0.44),
                    p(0.34, 0.24),
                    p(0.5, 0.14),
                    p(0.66, 0.24),
                    p(0.72, 0.44),
                    p(0.72, 0.6),
                    p(0.78, 0.7),
                    p(0.22, 0.7),
                ],
                stroke(color),
            ));
            painter.add(Shape::line(vec![p(0.42, 0.8), p(0.58, 0.8)], stroke(color)));
        }
        Icon::Sidebar => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.12, 0.18), p(0.88, 0.82)),
                CornerRadius::same(2),
                stroke(color),
                StrokeKind::Inside,
            );
            line(p(0.4, 0.2), p(0.4, 0.8));
            line(p(0.2, 0.36), p(0.32, 0.36));
            line(p(0.2, 0.5), p(0.32, 0.5));
        }
        Icon::Search => {
            painter.circle_stroke(p(0.44, 0.43), r.width() * 0.24, stroke(color));
            line(p(0.62, 0.62), p(0.86, 0.86));
        }
        Icon::ArrowRight => {
            line(p(0.22, 0.5), p(0.78, 0.5));
            painter.add(Shape::line(
                vec![p(0.54, 0.26), p(0.78, 0.5), p(0.54, 0.74)],
                stroke(color),
            ));
        }
        Icon::ChevronDown => {
            painter.add(Shape::line(
                vec![p(0.28, 0.4), p(0.5, 0.62), p(0.72, 0.4)],
                stroke(color),
            ));
        }
        Icon::ChevronRight => {
            painter.add(Shape::line(
                vec![p(0.4, 0.28), p(0.62, 0.5), p(0.4, 0.72)],
                stroke(color),
            ));
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(0.3, 0.18), p(0.82, 0.5), p(0.3, 0.82)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(0.25, 0.2), p(0.43, 0.8)), 1.0, color);
            painter.rect_filled(Rect::from_min_max(p(0.57, 0.2), p(0.75, 0.8)), 1.0, color);
        }
        Icon::Plus => {
            line(p(0.5, 0.18), p(0.5, 0.82));
            line(p(0.18, 0.5), p(0.82, 0.5));
        }
        Icon::Close => {
            line(p(0.25, 0.25), p(0.75, 0.75));
            line(p(0.75, 0.25), p(0.25, 0.75));
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![p(0.18, 0.52), p(0.42, 0.76), p(0.82, 0.26)],
                stroke(color),
            ));
        }
        Icon::Download => {
            line(p(0.5, 0.12), p(0.5, 0.58));
            painter.add(Shape::line(
                vec![p(0.3, 0.4), p(0.5, 0.6), p(0.7, 0.4)],
                stroke(color),
            ));
            line(p(0.16, 0.78), p(0.84, 0.78));
        }
        Icon::Dots => {
            for t in [0.26f32, 0.5, 0.74] {
                painter.circle_filled(p(t, 0.5), 1.7, color);
            }
        }
        Icon::Clock => {
            painter.circle_stroke(r.center(), r.width() * 0.38, stroke(color));
            line(p(0.5, 0.28), p(0.5, 0.52));
            line(p(0.5, 0.52), p(0.68, 0.62));
        }
        Icon::Calendar => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.12, 0.19), p(0.88, 0.9)),
                2,
                stroke(color),
                StrokeKind::Inside,
            );
            line(p(0.15, 0.44), p(0.85, 0.44));
            for x in [0.32, 0.68] {
                line(p(x, 0.09), p(x, 0.29));
            }
            line(p(0.3, 0.65), p(0.56, 0.65));
        }
        Icon::Info => {
            painter.circle_stroke(r.center(), r.width() * 0.38, stroke(color));
            painter.circle_filled(p(0.5, 0.3), 1.3, color);
            line(p(0.5, 0.45), p(0.5, 0.7));
        }
        Icon::Refresh => {
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = -0.33 + i as f32 / 24.0 * 0.88 * std::f32::consts::TAU;
                    Pos2::new(
                        r.center().x + a.cos() * r.width() * 0.32,
                        r.center().y + a.sin() * r.width() * 0.32,
                    )
                })
                .collect();
            painter.add(Shape::line(pts, stroke(color)));
            painter.add(Shape::line(
                vec![p(0.72, 0.12), p(0.9, 0.34), p(0.67, 0.37)],
                stroke(color),
            ));
        }
    }
}

pub fn icon(ui: &mut Ui, kind: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect.shrink(size * 0.1), kind, color);
    response
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = theme::ui(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color);
    let width = (galley.size().x + 18.0)
        .min(480.0)
        .min(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), alpha(color, 42));
    text_line(
        ui.painter(),
        rect.left_center() + Vec2::new(9.0, 0.0),
        width - 18.0,
        text,
        font,
        theme::tint(color, 0.45),
    );
    response.on_hover_text(text)
}

fn shadow(rect: Rect, radius: u8, offset: i8, blur: u8, opacity: u8) -> Shape {
    Shadow {
        offset: [0, offset],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(opacity),
    }
    .as_shape(rect, radius)
    .into()
}

// Follow the corners with the reflection. Its strength falls to zero on
// the lower edge, leaving the contact shadow visible there.
fn rim(rect: Rect, radius: u8, strength: u8) -> Shape {
    let mut edge = Vec::new();
    path::rounded_rectangle(
        &mut edge,
        rect.shrink(0.4),
        CornerRadius::same(radius).into(),
    );
    let stroke = PathStroke::new_uv(0.8_f32, move |_, p| {
        let light = ((rect.bottom() - p.y) / rect.height().max(1.0)).clamp(0.0, 1.0);
        alpha(Color32::WHITE, (strength as f32 * light) as u8)
    });
    PathShape::closed_line(edge, stroke).into()
}

fn glass_rect(ctx: &egui::Context, rect: Rect) -> Shape {
    Shape::Vec(vec![
        shadow(rect, 9, 7, 24, 27),
        theme::backdrop::frost(ctx, rect, 9).into(),
        Shape::rect_filled(rect, 9, alpha(Color32::WHITE, 11)),
        rim(rect, 9, 33),
    ])
}

pub fn glass_panel(ui: &mut Ui, margin: Margin, contents: impl FnOnce(&mut Ui)) {
    let background = ui.painter().add(Shape::Noop);
    let rect = Frame::NONE
        .inner_margin(margin)
        .show(ui, contents)
        .response
        .rect;
    if ui.is_rect_visible(rect) {
        ui.painter().set(background, glass_rect(ui.ctx(), rect));
    }
}

pub fn raised(painter: &egui::Painter, rect: Rect, radius: u8, fill: Color32) {
    painter.add(shadow(rect, radius, 3, 9, 23));
    painter.rect_filled(rect, radius, fill);
    painter.add(rim(rect, radius, 32));
}

pub fn focus_ring(painter: &egui::Painter, response: &Response) {
    if response.has_focus() {
        painter.rect_stroke(
            response.rect.expand(2.0),
            8,
            Stroke::new(1.2_f32, P.primary),
            StrokeKind::Outside,
        );
    }
}

pub fn text_line(
    painter: &egui::Painter,
    at: Pos2,
    width: f32,
    text: &str,
    font: egui::FontId,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = width.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.layout_job(job);
    painter.galley(at - Vec2::new(0.0, galley.size().y * 0.5), galley, color);
}

pub fn kbd(ui: &mut Ui, text: &str) {
    let font = theme::ui(10.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), P.muted);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 11.0, 21.0), Sense::hover());
    raised(ui.painter(), rect, 4, alpha(Color32::WHITE, 11));
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, P.text);
}

pub fn segmented(ui: &mut Ui, labels: &[&str], selected: usize, mono: bool) -> Option<usize> {
    let font = if mono {
        theme::mono(10.5)
    } else {
        theme::ui(12.5)
    };
    let widths: Vec<f32> = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), P.text)
                .size()
                .x
                + 20.0
        })
        .collect();
    let gap = 9.0;
    let total = widths.iter().sum::<f32>() + gap * labels.len().saturating_sub(1) as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, 30.0), Sense::hover());
    let mut chosen = None;
    let mut x = rect.left();
    for (index, label) in labels.iter().enumerate() {
        let segment = Rect::from_min_size(
            Pos2::new(x, rect.top()),
            Vec2::new(widths[index], rect.height()),
        );
        let id = ui.id().with(("segment", index));
        let response = ui.interact(segment, id, Sense::click());
        let active = index == selected;
        let strength = if response.hovered() {
            35
        } else if active {
            26
        } else {
            14
        };
        raised(ui.painter(), segment, 6, alpha(Color32::WHITE, strength));
        focus_ring(ui.painter(), &response);
        ui.painter().text(
            segment.center(),
            Align2::CENTER_CENTER,
            *label,
            font.clone(),
            if active { P.text } else { tint_text() },
        );
        if response.clicked() {
            chosen = Some(index);
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        x += widths[index] + gap;
    }
    chosen
}

struct ButtonStyle {
    fill: Color32,
    stroke_color: Color32,
    text_color: Color32,
    icon_color: Color32,
    height: f32,
    hover: Color32,
}

impl Default for ButtonStyle {
    fn default() -> Self {
        Self {
            fill: P.card,
            stroke_color: Color32::TRANSPARENT,
            text_color: P.text,
            icon_color: P.text,
            height: 32.0,
            hover: P.high,
        }
    }
}

fn button_with_icon(ui: &mut Ui, label: &str, glyph: Option<Icon>, style: ButtonStyle) -> Response {
    let ButtonStyle {
        fill,
        stroke_color,
        text_color,
        icon_color,
        height,
        hover,
    } = style;
    let text_font = theme::ui(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), text_font.clone(), text_color);
    let icon_w = if glyph.is_some() { 19.0 } else { 0.0 };
    let width = galley.size().x + icon_w + 26.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let is_primary = fill == P.primary || fill == P.amber;
    let fill = if response.hovered() { hover } else { fill };
    if is_primary {
        radial_glow(
            ui.painter(),
            rect.center_bottom(),
            width * 0.78,
            28.0,
            P.amber,
            22,
        );
        raised(ui.painter(), rect, 7, fill);
        ui.painter().add(rim(rect, 7, 76));
        let gleam = Rect::from_min_max(
            rect.left_top() + Vec2::new(3.0, 2.0),
            rect.right_top() + Vec2::new(-3.0, 7.0),
        );
        ui.painter().add(
            egui::epaint::RectShape::filled(gleam, 3, alpha(Color32::WHITE, 25))
                .with_blur_width(8.0),
        );
    } else if fill.a() > 0 && fill.a() < 255 {
        raised(ui.painter(), rect, 6, fill);
    } else {
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    }
    if stroke_color != Color32::TRANSPARENT {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, stroke_color),
            StrokeKind::Inside,
        );
    }
    focus_ring(ui.painter(), &response);
    let mut x = rect.left() + 12.0;
    if let Some(glyph) = glyph {
        let icon_rect =
            Rect::from_center_size(Pos2::new(x + 7.0, rect.center().y), Vec2::splat(18.0));
        paint_icon(ui.painter(), icon_rect, glyph, icon_color);
        x += 20.0;
    }
    ui.painter().text(
        Pos2::new(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        text_font,
        text_color,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

pub fn primary_button(ui: &mut Ui, label: &str, glyph: Option<Icon>) -> Response {
    button_with_icon(
        ui,
        label,
        glyph,
        ButtonStyle {
            fill: P.primary,
            hover: Color32::from_rgb(0xf0, 0x86, 0x42),
            ..Default::default()
        },
    )
}

pub fn secondary_button(ui: &mut Ui, label: &str, glyph: Option<Icon>) -> Response {
    button_with_icon(
        ui,
        label,
        glyph,
        ButtonStyle {
            fill: alpha(Color32::WHITE, 16),
            hover: alpha(Color32::WHITE, 31),
            ..Default::default()
        },
    )
}

pub fn ghost_button(ui: &mut Ui, label: &str, glyph: Option<Icon>) -> Response {
    button_with_icon(
        ui,
        label,
        glyph,
        ButtonStyle {
            fill: Color32::TRANSPARENT,
            text_color: P.muted,
            icon_color: P.muted,
            height: 30.0,
            ..Default::default()
        },
    )
}

pub fn danger_button(ui: &mut Ui, label: &str, glyph: Option<Icon>) -> Response {
    button_with_icon(
        ui,
        label,
        glyph,
        ButtonStyle {
            stroke_color: alpha(P.crimson, 90),
            icon_color: P.crimson,
            height: 34.0,
            ..Default::default()
        },
    )
}

pub fn tiny_button(ui: &mut Ui, label: &str) -> Response {
    button_with_icon(
        ui,
        label,
        None,
        ButtonStyle {
            stroke_color: P.border,
            height: 28.0,
            ..Default::default()
        },
    )
}

pub fn link(ui: &mut Ui, label: &str, glyph: Option<Icon>) -> Response {
    let font = theme::medium(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), P.primary);
    let icon_w = if glyph.is_some() { 15.0 } else { 0.0 };
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + icon_w, 18.0), Sense::click());
    let color = if response.hovered() {
        P.amber
    } else {
        P.primary
    };
    let mut x = rect.left();
    if let Some(glyph) = glyph {
        let icon_rect =
            Rect::from_center_size(Pos2::new(x + 6.0, rect.center().y), Vec2::splat(12.0));
        paint_icon(ui.painter(), icon_rect, glyph, color);
        x += 15.0;
    }
    ui.painter().text(
        Pos2::new(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

pub fn icon_button(ui: &mut Ui, glyph: Icon, hover: &str, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    if matches!(glyph, Icon::Dots | Icon::Sidebar) {
        let a = if response.hovered() {
            30
        } else if glyph == Icon::Dots {
            16
        } else {
            6
        };
        raised(ui.painter(), rect.shrink(1.0), 6, alpha(Color32::WHITE, a));
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(7), alpha(Color32::WHITE, 15));
    }
    focus_ring(ui.painter(), &response);
    let inset = match glyph {
        Icon::Dots => 7.0,
        Icon::Sidebar | Icon::Bell => 3.5,
        _ => 5.5,
    };
    paint_icon(ui.painter(), rect.shrink(inset), glyph, color);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if !hover.is_empty() {
        response.on_hover_text(hover)
    } else {
        response
    }
}

pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(38.0, 21.0), Sense::click());
    let track = if *on { P.primary } else { P.highest };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), track);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0_f32, alpha(P.border, if *on { 40 } else { 180 })),
        StrokeKind::Inside,
    );
    let knob_x = if *on {
        rect.right() - 10.5
    } else {
        rect.left() + 10.5
    };
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), 7.5, P.text);
    focus_ring(ui.painter(), &response);
    if response.clicked() {
        *on = !*on;
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let focused = ui.memory(|m| m.has_focus(Id::new("global-search")));
    Frame::new()
        .fill(alpha(Color32::from_gray(25), 158))
        .stroke(Stroke::new(
            1.0_f32,
            if focused {
                P.primary
            } else {
                Color32::from_black_alpha(56)
            },
        ))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(width - 18.0);
            ui.set_height(22.0);
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.horizontal_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                paint_icon(ui.painter(), rect, Icon::Search, tint_text());
                let edit = ui.add(
                    TextEdit::singleline(text)
                        .id(Id::new("global-search"))
                        .hint_text(RichTextCompat::hint(hint))
                        .frame(false)
                        .font(theme::ui(13.0))
                        .desired_width((width - 105.0).max(60.0))
                        .text_color(P.text),
                );
                kbd(
                    ui,
                    if cfg!(target_os = "macos") {
                        "Cmd"
                    } else {
                        "Ctrl"
                    },
                );
                kbd(ui, "K");
                edit
            })
            .inner
        })
        .inner
}

pub fn popup(ui: &Ui, button: &Response, contents: impl FnOnce(&mut Ui)) {
    let id = button.id.with("choices");
    if button.clicked() {
        ui.memory_mut(|memory| memory.toggle_popup(id));
    }
    let side = if ui.ctx().screen_rect().bottom() - button.rect.bottom() < 145.0 {
        egui::AboveOrBelow::Above
    } else {
        egui::AboveOrBelow::Below
    };
    // egui anchors popups on the left edge. Align our menu with the trigger's
    // right edge without changing the actual click target.
    let mut anchor = button.clone();
    anchor.rect.min.x = anchor.rect.right() - 164.0;
    anchor.rect = anchor.rect.expand2(Vec2::new(0.0, 5.0));
    egui::popup::popup_above_or_below_widget(
        ui,
        id,
        &anchor,
        side,
        egui::popup::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            contents(ui);
        },
    );
}

pub fn options(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    let button = icon_button(ui, Icon::Dots, title, P.text);
    popup(ui, &button, contents);
}

pub fn period_button(ui: &mut Ui, period: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(129.0, 32.0), Sense::click());
    let strength = if response.hovered() { 31 } else { 16 };
    raised(ui.painter(), rect, 6, alpha(Color32::WHITE, strength));
    focus_ring(ui.painter(), &response);
    let center = rect.left_center();
    for (glyph, offset) in [
        (Icon::Calendar, 17.0),
        (Icon::ChevronDown, rect.width() - 16.0),
    ] {
        paint_icon(
            ui.painter(),
            Rect::from_center_size(center + Vec2::new(offset, 0.0), Vec2::splat(18.0)),
            glyph,
            P.text,
        );
    }
    ui.painter().text(
        center + Vec2::new(34.0, 0.0),
        Align2::LEFT_CENTER,
        period,
        theme::medium(12.5),
        P.text,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn tint_text() -> Color32 {
    theme::tint(P.muted, 0.45)
}

/// Small compatibility helper so the body of `search_field` stays readable.
struct RichTextCompat;
impl RichTextCompat {
    fn hint(text: &str) -> egui::WidgetText {
        egui::RichText::new(text)
            .font(theme::ui(13.0))
            .color(P.muted)
            .into()
    }
}

pub fn rule(ui: &mut Ui, alpha_value: u8) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, alpha(P.border, alpha_value));
}

/// Smooth elliptical falloff used to build the window atmosphere.
pub fn radial_glow(
    painter: &egui::Painter,
    center: Pos2,
    radius_x: f32,
    radius_y: f32,
    color: Color32,
    center_alpha: u8,
) {
    let segments = 96usize;
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex {
        pos: center,
        uv: WHITE_UV,
        color: alpha(color, center_alpha),
    });
    for ring in 0..3 {
        let t = match ring {
            0 => 0.48,
            1 => 0.78,
            _ => 1.0,
        };
        let ring_alpha = if ring == 0 {
            (center_alpha as f32 * 0.55) as u8
        } else if ring == 1 {
            (center_alpha as f32 * 0.22) as u8
        } else {
            0
        };
        for i in 0..=segments {
            let a = i as f32 / segments as f32 * std::f32::consts::TAU;
            mesh.vertices.push(Vertex {
                pos: Pos2::new(
                    center.x + a.cos() * radius_x * t,
                    center.y + a.sin() * radius_y * t,
                ),
                uv: WHITE_UV,
                color: alpha(color, ring_alpha),
            });
        }
    }
    let ring_start = 1u32;
    for i in 0..segments as u32 {
        mesh.add_triangle(0, ring_start + i, ring_start + i + 1);
    }
    let second = ring_start + segments as u32 + 1;
    for i in 0..segments as u32 {
        let a = ring_start + i;
        let b = ring_start + i + 1;
        let c = second + i;
        let d = second + i + 1;
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(b, d, c);
    }
    let third = second + segments as u32 + 1;
    for i in 0..segments as u32 {
        let a = second + i;
        let b = second + i + 1;
        let c = third + i;
        let d = third + i + 1;
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(b, d, c);
    }
    painter.add(Shape::mesh(mesh));
}

/// Fine film grain over the whole window. Loaded once and repeated.
pub fn paint_grain(ctx: &egui::Context, handle: &mut Option<TextureHandle>, screen: Rect) {
    if handle.is_none() {
        let size = 160usize;
        let mut pixels = Vec::with_capacity(size * size);
        for y in 0..size as u32 {
            for x in 0..size as u32 {
                let mut n = x
                    .wrapping_mul(0x1f12_3bb5)
                    .wrapping_add(y.wrapping_mul(0x27d4_eb2d));
                n ^= n >> 15;
                n = n.wrapping_mul(0x85eb_ca6b);
                n ^= n >> 13;
                let v = (n % 21) as u8;
                pixels.push(Color32::from_rgba_premultiplied(v, v, v, 42));
            }
        }
        let image = ColorImage {
            size: [size, size],
            pixels,
        };
        *handle = Some(ctx.load_texture("window-grain", image, TextureOptions::LINEAR_REPEAT));
    }
    if let Some(texture) = handle {
        let mut mesh = Mesh::with_texture(texture.id());
        let density = ctx.pixels_per_point().sqrt() / 160.0;
        let columns = [(0.0, 0), (0.2, 40), (0.56, 255), (0.75, 196), (1.0, 60)];
        for (row, (v, fade)) in [(0.0, 0.62), (0.23, 1.0), (0.67, 0.0)]
            .into_iter()
            .enumerate()
        {
            for (col, (u, strength)) in columns.into_iter().enumerate() {
                let offset = screen.size() * Vec2::new(u, v);
                mesh.vertices.push(Vertex {
                    pos: screen.min + offset,
                    uv: (offset * density).to_pos2(),
                    color: alpha(Color32::WHITE, (strength as f32 * fade) as u8),
                });
                if row > 0 && col > 0 {
                    let i = mesh.vertices.len() as u32 - 1;
                    let prev = i - columns.len() as u32;
                    mesh.add_triangle(prev - 1, prev, i);
                    mesh.add_triangle(prev - 1, i, i - 1);
                }
            }
        }
        ctx.layer_painter(egui::LayerId::background()).add(mesh);
    }
}

/// Dual ambient radial glow: warm amber/copper upper-right/center-right,
/// subtle cool teal/slate upper-left/sidebar.
pub fn ambient_backdrop(ctx: &egui::Context, sidebar: f32, grain: &mut Option<TextureHandle>) {
    theme::backdrop::paint(ctx, sidebar);
    paint_grain(ctx, grain, ctx.screen_rect());
}

pub fn process_icon(painter: &egui::Painter, id: egui::TextureId, center: Pos2, size: f32) {
    painter.image(
        id,
        Rect::from_center_size(center, Vec2::splat(size)),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// Glassmorphic process summary card matching Movix's top quick-access cards.
pub fn process_card(
    ui: &mut Ui,
    title: &str,
    rate_line: &str,
    total_line: &str,
    width: f32,
    icon: Option<egui::TextureId>,
) -> Response {
    let height = theme::vertical(ui, 70.0, 84.0, 92.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    ui.painter().add(glass_rect(ui.ctx(), rect));
    focus_ring(ui.painter(), &response);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(9), alpha(Color32::WHITE, 9));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let pad = if width < 215.0 { 11.0 } else { 16.0 };
    let btn_rect = Rect::from_center_size(
        Pos2::new(rect.right() - pad - 14.0, rect.center().y),
        Vec2::splat(28.0),
    );
    let left = rect.left() + pad;
    let available = btn_rect.left() - left - 6.0;
    let icon_width = if let Some(id) = icon {
        process_icon(
            ui.painter(),
            id,
            Pos2::new(left + 10.0, rect.center().y - 18.0),
            20.0,
        );
        27.0
    } else {
        0.0
    };
    for (indent, offset, text, size, color) in [
        (icon_width, -18.0, title, 15.5, P.text),
        (0.0, 5.0, rate_line, 12.0, P.muted),
        (0.0, 21.0, total_line, 12.0, P.muted),
    ] {
        text_line(
            ui.painter(),
            Pos2::new(left + indent, rect.center().y + offset),
            available - indent,
            text,
            theme::ui(size),
            color,
        );
    }
    raised(
        ui.painter(),
        btn_rect,
        6,
        alpha(Color32::WHITE, if response.hovered() { 34 } else { 18 }),
    );
    paint_icon(ui.painter(), btn_rect.shrink(6.0), Icon::ArrowRight, P.text);

    response.on_hover_text(format!("{title}\n{rate_line} · {total_line}"))
}

/// Soft colored pill used in the intensity legend.
pub fn swatch(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
}
