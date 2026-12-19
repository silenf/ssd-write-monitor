use crate::metrics::{
    fmt_bytes, fmt_rate_precise, AppRow, CategorySlice, ChartPoint, Dashboard, HourBucket,
};
use crate::theme::{self, alpha, Palette, P};
use crate::widgets;
use chrono::{Duration, NaiveDateTime};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};
use eframe::epaint::{PathShape, PathStroke, Vertex, WHITE_UV};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChartMode {
    Rate,
    Cumulative,
}

fn dash_line(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke, dash: f32, gap: f32) {
    let delta = b - a;
    let length = delta.length();
    if length <= 0.0 {
        return;
    }
    let dir = delta / length;
    let mut x = 0.0;
    while x < length {
        let end = (x + dash).min(length);
        painter.line_segment([a + dir * x, a + dir * end], stroke);
        x += dash + gap;
    }
}

fn nice_ceiling(value: f64) -> f64 {
    if !value.is_finite() || value <= 0.0 {
        return 1.0;
    }
    let exponent = value.log10().floor();
    let base = 10f64.powf(exponent);
    let n = value / base;
    let steps = [1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0];
    let nice = steps
        .iter()
        .copied()
        .find(|step| *step >= n)
        .unwrap_or(10.0);
    nice * base
}

fn rate_label(rate: f64) -> String {
    if rate > 0.0 && rate < 0.01 {
        "<0.01 B/s".to_owned()
    } else if rate > 0.0 && rate < 5.0 && rate.fract() != 0.0 {
        format!("{rate:.2} B/s")
    } else {
        fmt_rate_precise(rate)
    }
}

fn point_x(rect: Rect, ts: NaiveDateTime, start: NaiveDateTime, span: i64) -> f32 {
    if span <= 0 {
        return rect.center().x;
    }
    let t = (ts - start).num_seconds() as f32 / span as f32;
    rect.left() + rect.width() * t.clamp(0.0, 1.0)
}

fn gradient_area(painter: &egui::Painter, points: &[Pos2], bottom: f32, color: Color32) {
    let mut mesh = Mesh::default();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let base_idx = mesh.vertices.len() as u32;
        mesh.vertices.push(Vertex {
            pos: a,
            uv: WHITE_UV,
            color,
        });
        mesh.vertices.push(Vertex {
            pos: b,
            uv: WHITE_UV,
            color,
        });
        mesh.vertices.push(Vertex {
            pos: Pos2::new(b.x, bottom),
            uv: WHITE_UV,
            color: alpha(color, 0),
        });
        mesh.vertices.push(Vertex {
            pos: Pos2::new(a.x, bottom),
            uv: WHITE_UV,
            color: alpha(color, 0),
        });
        mesh.add_triangle(base_idx, base_idx + 1, base_idx + 2);
        mesh.add_triangle(base_idx, base_idx + 2, base_idx + 3);
    }
    painter.add(Shape::mesh(mesh));
}

fn dot_matrix_baseline(painter: &egui::Painter, plot: Rect, points: &[ChartPoint]) {
    let dot_step_x = 7.2;
    let dot_step_y = 7.0;
    let max_rows = 5usize;
    let cols = ((plot.width() / dot_step_x).floor() as usize).max(1);
    let max_rate = points
        .iter()
        .map(|p| p.process.max(p.physical * 0.25))
        .fold(1.0f64, f64::max);

    for col in 0..cols {
        let t = col as f32 / cols.max(1) as f32;
        let idx = ((t * (points.len().saturating_sub(1)) as f32).round() as usize)
            .min(points.len().saturating_sub(1));
        let val = points
            .get(idx)
            .map(|p| (p.process / max_rate).clamp(0.15, 1.0))
            .unwrap_or(0.2);
        let active_rows = ((val * max_rows as f64).round() as usize).clamp(1, max_rows);
        let x = plot.left() + col as f32 * dot_step_x + 2.0;
        for row in 0..active_rows {
            let y = plot.bottom() - 4.0 - row as f32 * dot_step_y;
            let fade = 1.0 - (row as f32 / max_rows as f32) * 0.45;
            let a = (50.0 * fade) as u8;
            painter.circle_filled(Pos2::new(x, y), 1.9, alpha(P.outline, a));
        }
    }
}

pub fn line_chart(
    ui: &mut Ui,
    dash: &Dashboard,
    window_hours: i64,
    log_scale: bool,
    mode: ChartMode,
    height: f32,
    icon_for: impl Fn(&str) -> Option<egui::TextureId>,
) -> Response {
    let (canvas, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        Sense::click_and_drag(),
    );
    let painter = ui.painter_at(canvas);
    let plot = Rect::from_min_max(
        canvas.min + Vec2::new(82.0, 12.0),
        canvas.max - Vec2::new(3.0, 32.0),
    );
    let points = &dash.points;
    let rows = if plot.height() < 140.0 { 4 } else { 5 };
    for i in 0..=rows {
        let t = i as f32 / rows as f32;
        let y = plot.bottom() - plot.height() * t;
        let strength = (28.0 - t * 15.0) as u8;
        dash_line(
            &painter,
            Pos2::new(plot.left(), y),
            Pos2::new(plot.right(), y),
            Stroke::new(0.9_f32, alpha(Color32::WHITE, strength)),
            4.0,
            4.0,
        );
    }
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        painter.text(
            canvas.center(),
            Align2::CENTER_CENTER,
            "Waiting for samples",
            theme::ui(13.0),
            P.muted,
        );
        return response;
    };

    let start = first.ts_local;
    let end = last.ts_local;
    let elapsed = (end - start).num_seconds().max(0);
    let span = elapsed.max(1);

    const BYTES_PER_GB: f64 = (1u64 << 30) as f64;
    let cumulative: Vec<f64> = if mode == ChartMode::Cumulative {
        let mut sum = 0u64;
        points
            .iter()
            .map(|p| {
                sum += p.physical_bytes;
                sum as f64 / BYTES_PER_GB
            })
            .collect()
    } else {
        Vec::new()
    };

    let rate_max = points
        .iter()
        .map(|p| p.physical.max(p.process))
        .fold(0.0f64, f64::max);
    let y_max = if mode == ChartMode::Cumulative {
        cumulative.last().copied().unwrap_or(1.0).max(0.01)
    } else {
        nice_ceiling(rate_max * 1.12).max(1.0)
    };

    dot_matrix_baseline(&painter, plot, points);

    for i in 0..=rows {
        let t = i as f32 / rows as f32;
        let y = plot.bottom() - plot.height() * t;
        let value = y_max * i as f64 / rows as f64;
        let label = match mode {
            ChartMode::Cumulative if y_max < 1.0 => format!("{:.1} MB", value * 1024.0),
            ChartMode::Cumulative => format!("{value:.1} GB"),
            ChartMode::Rate => rate_label(value),
        };
        painter.text(
            Pos2::new(canvas.left(), y),
            Align2::LEFT_CENTER,
            label,
            theme::ui(11.5),
            theme::tint(P.muted, 0.64),
        );
    }

    let transform = |p: &ChartPoint, index: usize| -> Pos2 {
        let x = point_x(plot, p.ts_local, start, span);
        let norm = if mode == ChartMode::Cumulative {
            let value = cumulative.get(index).copied().unwrap_or(0.0);
            (value / y_max).clamp(0.0, 1.0)
        } else {
            let value = p.physical;
            if log_scale {
                let v = (value / 1024.0).max(0.0);
                ((v + 1.0).ln() / (y_max / 1024.0 + 1.0).ln()).clamp(0.0, 1.0)
            } else {
                (value / y_max).clamp(0.0, 1.0)
            }
        };
        Pos2::new(x, plot.bottom() - plot.height() * norm as f32)
    };

    let positions: Vec<Pos2> = points
        .iter()
        .enumerate()
        .map(|(i, p)| transform(p, i))
        .collect();

    let olive = P.chart_line;
    if positions.len() > 1 {
        gradient_area(&painter, &positions, plot.bottom(), alpha(olive, 32));
        painter.add(Shape::line(positions.clone(), Stroke::new(1.6_f32, olive)));
    } else {
        painter.circle_filled(positions[0], 2.6, olive);
    }

    let label_count = elapsed.min(if plot.width() > 700.0 { 6 } else { 4 });
    let intervals = label_count.max(1);
    let step = elapsed / intervals;
    let time_format = if step < 60 {
        "%H:%M:%S"
    } else if window_hours <= 36 || elapsed < 86_400 {
        "%H:%M"
    } else if step < 86_400 {
        "%b %-d %H:%M"
    } else {
        "%b %-d"
    };
    for i in 0..=label_count {
        let t = i as f32 / intervals as f32;
        let ts = start + Duration::seconds(elapsed * i / intervals);
        let label = if i > 0 && i == label_count && window_hours <= 24 {
            "Now".to_owned()
        } else {
            ts.format(time_format).to_string()
        };
        let align = if i == 0 {
            Align2::LEFT_CENTER
        } else if i == label_count {
            Align2::RIGHT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        painter.text(
            Pos2::new(plot.left() + plot.width() * t, canvas.bottom() - 9.0),
            align,
            label,
            theme::ui(11.5),
            theme::tint(P.muted, 0.64),
        );
    }

    if let Some(pointer) = response.hover_pos() {
        if plot.contains(pointer) {
            let nearest = positions.iter().enumerate().min_by(|(_, a), (_, b)| {
                (a.x - pointer.x).abs().total_cmp(&(b.x - pointer.x).abs())
            });
            if let Some((index, &pos)) = nearest {
                let point = &points[index];
                dash_line(
                    &painter,
                    Pos2::new(pos.x, plot.top()),
                    Pos2::new(pos.x, plot.bottom()),
                    Stroke::new(1.0_f32, alpha(olive, 192)),
                    4.0,
                    4.0,
                );
                painter.circle_filled(pos, 3.5, P.card);
                painter.circle_stroke(pos, 3.5, Stroke::new(1.5_f32, olive));

                let width = 196.0;
                let x = if pos.x + width + 12.0 > plot.right() {
                    pos.x - width - 10.0
                } else {
                    pos.x + 10.0
                };
                let y = (pos.y - 43.0).clamp(plot.top(), (plot.bottom() - 76.0).max(plot.top()));
                let tip = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, 76.0));
                widgets::raised(&painter, tip, 8, Color32::from_rgb(0x17, 0x1b, 0x24));
                painter.text(
                    Pos2::new(tip.left() + 12.0, tip.top() + 17.0),
                    Align2::LEFT_CENTER,
                    point.ts_local.format("%a, %b %-d  ·  %H:%M:%S").to_string(),
                    theme::ui(12.0),
                    P.text,
                );
                painter.text(
                    Pos2::new(tip.left() + 12.0, tip.top() + 39.0),
                    Align2::LEFT_CENTER,
                    if mode == ChartMode::Cumulative {
                        "Cumulative"
                    } else {
                        "Write Rate"
                    },
                    theme::ui(11.5),
                    P.muted,
                );
                let value = match mode {
                    ChartMode::Cumulative if cumulative[index] < 1.0 => {
                        fmt_bytes((cumulative[index] * BYTES_PER_GB) as u64)
                    }
                    ChartMode::Cumulative => format!("{:.2} GB", cumulative[index]),
                    ChartMode::Rate => rate_label(point.physical),
                };
                painter.text(
                    Pos2::new(tip.right() - 12.0, tip.top() + 39.0),
                    Align2::RIGHT_CENTER,
                    value,
                    theme::ui(11.5),
                    P.text,
                );
                painter.text(
                    Pos2::new(tip.left() + 12.0, tip.top() + 59.0),
                    Align2::LEFT_CENTER,
                    "Top",
                    theme::ui(11.5),
                    P.muted,
                );
                let name = point.top_process.as_deref().unwrap_or("No process");
                let icon = icon_for(name);
                let label = painter.text(
                    Pos2::new(tip.right() - 12.0, tip.top() + 59.0),
                    Align2::RIGHT_CENTER,
                    ellipsize(name, if icon.is_some() { 17 } else { 20 }),
                    theme::mono(10.5),
                    P.text,
                );
                if let Some(id) = icon {
                    widgets::process_icon(
                        &painter,
                        id,
                        label.left_center() - Vec2::new(11.0, 0.0),
                        14.0,
                    );
                }
            }
        }
    }

    response
}

pub fn ellipsize(text: &str, chars: usize) -> String {
    if text.chars().count() <= chars {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn intensity(app: &AppRow) -> Color32 {
    if app.share_pct >= 8.0 || app.avg_rate >= 5.0 * (1u64 << 20) as f64 {
        P.crimson
    } else if app.avg_rate >= 0.2 * (1u64 << 20) as f64 {
        P.blue
    } else {
        P.sage
    }
}

/// Vertical mini bar chart for the intensity card.
pub fn mini_bars<'a>(
    ui: &mut Ui,
    apps: &'a [AppRow],
    height: f32,
) -> Option<(&'a AppRow, Response)> {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let rows = &apps[..apps.len().min(12)];
    if rows.is_empty() {
        return None;
    }
    let gap = 4.0;
    let bar_w = ((rect.width() + gap) / rows.len() as f32 - gap).clamp(2.0, 8.0);
    let total_w = rows.len() as f32 * bar_w + (rows.len().saturating_sub(1)) as f32 * gap;
    let start_x = rect.right() - total_w;
    // Include the gap between bars so even a short, narrow column is easy to inspect.
    let hovered = response.hover_pos().and_then(|pos| {
        let dx = pos.x - start_x + gap * 0.5;
        (dx >= 0.0).then(|| (dx / (bar_w + gap)) as usize)
    });
    let max = rows.iter().map(|a| a.avg_rate).fold(1.0f64, f64::max);
    let blue = Color32::from_rgb(0x39, 0x66, 0xa0);
    for (i, app) in rows.iter().enumerate() {
        let value = (app.avg_rate / max).sqrt().clamp(0.12, 1.0) as f32;
        let h = (rect.height() - 4.0) * value;
        let x = start_x + i as f32 * (bar_w + gap);
        let bar = Rect::from_min_max(
            Pos2::new(x, rect.bottom() - h),
            Pos2::new(x + bar_w, rect.bottom()),
        );
        let color = if hovered == Some(i) {
            P.blue
        } else {
            alpha(blue, (100.0 + value * 155.0) as u8)
        };
        painter.rect_filled(bar, 1, color);
    }
    Some((rows.get(hovered?)?, response))
}

fn arc_points(center: Pos2, radius: f32, start: f64, end: f64, steps: usize) -> Vec<Pos2> {
    (0..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let angle = start + (end - start) * t;
            Pos2::new(
                center.x + radius * angle.cos() as f32,
                center.y + radius * angle.sin() as f32,
            )
        })
        .collect()
}

/// Segmented orange donut ring for top-writer share.
pub fn donut_segments(ui: &mut Ui, values: &[f64], size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let center = rect.center();
    let stroke = (size * 0.14).clamp(9.0, 16.0);
    let radius = (size - stroke) * 0.5 - 0.5;
    let painter = ui.painter_at(rect);
    let track = Color32::from_rgb(0x3a, 0x37, 0x32);
    let total: f64 = values.iter().sum();
    if total <= 0.0 {
        let mut ring = arc_points(center, radius, 0.0, std::f64::consts::TAU, 96);
        ring.pop();
        painter.add(PathShape::closed_line(ring, PathStroke::new(stroke, track)));
        return response;
    }
    let colors = [
        P.amber,
        Color32::from_rgb(0x7f, 0x4d, 0x32),
        Color32::from_rgb(0x53, 0x40, 0x32),
        track,
    ];
    let mut cursor = -std::f64::consts::FRAC_PI_2;
    for (i, value) in values.iter().enumerate() {
        if *value <= 0.0 {
            continue;
        }
        let sweep = value / total * std::f64::consts::TAU;
        let gap = (sweep * 0.15).min(0.045);
        let start = cursor + gap * 0.5;
        let end = cursor + sweep - gap * 0.5;
        if end > start {
            let pts = arc_points(center, radius, start, end, 72);
            painter.add(Shape::Path(PathShape::line(
                pts,
                PathStroke::new(stroke, colors[i.min(colors.len() - 1)]),
            )));
        }
        cursor += sweep;
    }
    response
}

pub fn category_color(slice: &CategorySlice) -> Color32 {
    match slice.group {
        crate::metrics::DonutGroup::Browsers => P.primary,
        crate::metrics::DonutGroup::Search => P.crimson,
        crate::metrics::DonutGroup::System => P.blue,
        crate::metrics::DonutGroup::Developer => P.sage,
        crate::metrics::DonutGroup::Other => P.highest,
    }
}

pub fn rhythm_grid(ui: &mut Ui, rhythm: &[u64; 24], peak_hour: usize, current_hour: Option<usize>) {
    let max = rhythm.iter().copied().max().unwrap_or(0).max(1);
    let gap = 6.0;
    let width = ui.available_width();
    let cell_w = ((width - gap * 11.0) / 12.0).max(8.0);
    let cell_h = 32.0;
    let total_h = 2.0 * (cell_h + 18.0) + 8.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, total_h), Sense::hover());
    let painter = ui.painter();
    for (hour, &value) in rhythm.iter().enumerate() {
        let row = hour / 12;
        let col = hour % 12;
        let x = rect.left() + col as f32 * (cell_w + gap);
        let y = rect.top() + row as f32 * (cell_h + 22.0);
        let cell = Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_w, cell_h));
        let intensity = (value as f64 / max as f64).sqrt() as f32;
        let dim = current_hour.map(|c| hour > c).unwrap_or(false)
            && current_hour.is_some()
            && peak_hour != hour;
        let fill = if value == 0 {
            P.container
        } else if intensity < 0.30 {
            alpha(P.sage, 55)
        } else if intensity < 0.62 {
            alpha(P.sage, 120)
        } else if intensity < 0.86 {
            alpha(P.sage, 185)
        } else {
            P.sage
        };
        let fill = if dim { alpha(fill, 38) } else { fill };
        painter.rect_filled(cell, CornerRadius::same(4), fill);
        painter.rect_stroke(
            cell,
            CornerRadius::same(4),
            Stroke::new(
                1.0_f32,
                if hour == peak_hour {
                    alpha(P.sage, 210)
                } else {
                    alpha(P.border, 60)
                },
            ),
            StrokeKind::Inside,
        );
        let label_color = if hour == peak_hour {
            P.sage
        } else if dim {
            alpha(P.outline, 90)
        } else {
            P.outline
        };
        painter.text(
            Pos2::new(cell.center().x, cell.bottom() + 9.0),
            Align2::CENTER_CENTER,
            format!("{hour:02}"),
            theme::mono(10.0),
            label_color,
        );
    }
}

pub fn spike_chart(ui: &mut Ui, spikes: &[HourBucket], alert_limit: f64, height: f32) -> Response {
    let (canvas, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(canvas);
    if spikes.is_empty() {
        painter.text(
            canvas.center(),
            Align2::CENTER_CENTER,
            "No hourly samples",
            theme::ui(11.0),
            P.faint,
        );
        return response;
    }
    let plot = Rect::from_min_max(
        canvas.min + Vec2::new(76.0, 12.0),
        canvas.max - Vec2::new(4.0, 28.0),
    );
    let max = spikes
        .iter()
        .map(|h| h.disk_bytes as f64 / (1u64 << 30) as f64)
        .fold(alert_limit * 1.15, f64::max);
    let y_max = nice_ceiling(max);
    let span = spikes.len().saturating_sub(1).max(1) as f32;
    let value_at = |i: usize| spikes[i].disk_bytes as f64 / (1u64 << 30) as f64;

    for i in 0..3 {
        let t = i as f32 / 2.0;
        let y = plot.bottom() - plot.height() * t;
        dash_line(
            &painter,
            Pos2::new(plot.left(), y),
            Pos2::new(plot.right(), y),
            Stroke::new(1.0_f32, alpha(Color32::WHITE, 22)),
            4.0,
            4.0,
        );
        painter.text(
            Pos2::new(canvas.left(), y),
            Align2::LEFT_CENTER,
            format!("{} GB", y_max * t as f64),
            theme::ui(11.5),
            theme::tint(P.muted, 0.64),
        );
    }

    let alert_y = plot.bottom() - plot.height() * (alert_limit / y_max).clamp(0.0, 1.0) as f32;
    dash_line(
        &painter,
        Pos2::new(plot.left(), alert_y),
        Pos2::new(plot.right(), alert_y),
        Stroke::new(1.0_f32, alpha(P.crimson, 150)),
        4.0,
        4.0,
    );

    let pts: Vec<Pos2> = spikes
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let x = plot.left() + plot.width() * (i as f32 / span);
            let value = (value_at(i) / y_max).clamp(0.0, 1.0) as f32;
            Pos2::new(x, plot.bottom() - plot.height() * value)
        })
        .collect();
    let (peak_idx, _) = spikes
        .iter()
        .enumerate()
        .max_by_key(|(_, h)| h.disk_bytes)
        .unwrap_or((0, &spikes[0]));
    let peak = pts[peak_idx];
    if pts.len() > 1 {
        gradient_area(&painter, &pts, plot.bottom(), alpha(P.chart_line, 32));
        painter.add(Shape::line(pts, Stroke::new(1.6_f32, P.chart_line)));
    }
    painter.circle_filled(peak, 3.2, P.crimson);

    let label_count =
        (spikes.len().saturating_sub(1)).clamp(1, if plot.width() > 440.0 { 7 } else { 4 });
    for i in 0..=label_count {
        let t = i as f32 / label_count as f32;
        let idx = (t * span).round() as usize;
        let label = spikes
            .get(idx)
            .map(|h| h.hour_local.format("%H:%M").to_string())
            .unwrap_or_default();
        let align = if i == 0 {
            Align2::LEFT_CENTER
        } else if i == label_count {
            Align2::RIGHT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        painter.text(
            Pos2::new(plot.left() + plot.width() * t, canvas.bottom() - 12.0),
            align,
            label,
            theme::ui(11.5),
            theme::tint(P.muted, 0.64),
        );
    }

    response
}

pub fn legend_line(ui: &mut Ui, color: Color32, label: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 2.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(1), color);
        ui.label(
            egui::RichText::new(label)
                .font(theme::ui(10.5))
                .color(P.muted),
        );
    });
}

pub fn palette_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
}

pub fn _palette_guard(_p: Palette) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart_text(mode: ChartMode, hours: i64, height: f32, samples: &[(i64, u64)]) -> Vec<String> {
        let dash = Dashboard {
            points: samples
                .iter()
                .map(|&(seconds, bytes)| ChartPoint {
                    ts_local: NaiveDateTime::default() + Duration::seconds(seconds),
                    physical: bytes as f64 / 200.0,
                    process: 0.0,
                    physical_bytes: bytes,
                    process_bytes: 0,
                    top_process: None,
                })
                .collect(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, height))),
            events: vec![egui::Event::PointerMoved(Pos2::new(890.0, 52.0))],
            ..Default::default()
        };
        let draw = |ctx: &egui::Context| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    line_chart(ui, &dash, hours, false, mode, height, |_| None);
                });
        };
        // egui uses the previous frame's widget bounds for hit testing.
        let _ = ctx.run(input.clone(), draw);
        let output = ctx.run(input, draw);
        for shape in &output.shapes {
            if let Shape::Text(text) = &shape.shape {
                if text.galley.text() == "Top" {
                    assert!(
                        text.visual_bounding_rect().bottom() <= height - 32.0,
                        "The writer tooltip reaches into the time axis"
                    );
                }
            }
        }
        output
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn single_sample_shows_its_time_once_even_in_a_week_window() {
        for hours in [24, 168] {
            let text = chart_text(ChartMode::Rate, hours, 184.0, &[(7, 0)]);
            let times: Vec<_> = text
                .iter()
                .skip(6)
                .take_while(|s| !s.contains('·'))
                .collect();
            assert_eq!(times, ["00:00:07"], "{text:?}");
        }
    }

    #[test]
    fn short_capture_has_distinct_second_labels() {
        let text = chart_text(ChartMode::Cumulative, 168, 184.0, &[(0, 1024), (2, 3072)]);
        assert_eq!(&text[6..9], ["00:00:00", "00:00:01", "00:00:02"]);
    }

    #[test]
    fn hover_near_the_last_sample_reports_the_running_total() {
        let text = chart_text(ChartMode::Cumulative, 24, 184.0, &[(0, 1024), (2, 3072)]);
        assert!(
            text.windows(2).any(|pair| pair == ["Cumulative", "4 KB"]),
            "{text:?}"
        );
    }

    #[test]
    fn small_totals_have_distinct_mb_ticks_and_a_byte_sized_hover() {
        let text = chart_text(ChartMode::Cumulative, 24, 184.0, &[(0, 1)]);
        assert_eq!(
            &text[..6],
            ["0.0 MB", "2.0 MB", "4.1 MB", "6.1 MB", "8.2 MB", "10.2 MB"]
        );
        assert!(text.iter().any(|s| s == "1 B"), "{text:?}");
    }

    #[test]
    fn short_plot_keeps_four_rate_intervals_and_sub_byte_hover() {
        let text = chart_text(ChartMode::Rate, 24, 183.0, &[(0, 50)]);
        assert_eq!(
            &text[..5],
            ["0 B/s", "0.25 B/s", "0.50 B/s", "0.75 B/s", "1 B/s"]
        );
        assert!(
            text.windows(2)
                .any(|pair| pair == ["Write Rate", "0.25 B/s"]),
            "{text:?}"
        );
    }

    #[test]
    fn tiny_positive_rate_is_not_reported_as_zero() {
        let text = chart_text(ChartMode::Rate, 24, 184.0, &[(0, 1)]);
        assert!(text.iter().any(|s| s == "<0.01 B/s"), "{text:?}");
    }

    #[test]
    fn normal_day_retains_gb_ticks_and_now() {
        let text = chart_text(
            ChartMode::Cumulative,
            24,
            184.0,
            &[(0, 0), (86400, 5 << 30)],
        );
        assert_eq!(text[5], "5.0 GB");
        assert_eq!(text[6], "00:00");
        assert_eq!(text[12], "Now");
        assert!(text.iter().any(|s| s == "5.00 GB"), "{text:?}");
    }

    #[test]
    fn intensity_bar_hover_identifies_the_matching_writer() {
        let app = |name: &str, avg_rate| AppRow {
            name: name.to_owned(),
            avg_rate,
            bytes: 100,
            share_pct: 50.0,
            peak_rate: avg_rate,
            write_ops: 1.0,
            top_pid: 1,
            instances: 1,
            category: crate::metrics::Category::Browser,
        };
        let writers = [app("Chrome", 100.0), app("Safari", 10.0)];
        let ctx = egui::Context::default();
        for (x, expected) in [(35.0, None), (84.0, Some("Chrome")), (96.0, Some("Safari"))] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 80.0))),
                events: vec![egui::Event::PointerMoved(Pos2::new(x, 50.0))],
                ..Default::default()
            };
            let mut hovered = None;
            for _ in 0..2 {
                let _ = ctx.run(input.clone(), |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            hovered =
                                mini_bars(ui, &writers, 60.0).map(|(app, _)| app.name.as_str());
                        });
                });
            }
            assert_eq!(hovered, expected);
        }
    }

    #[test]
    fn empty_chart_only_shows_waiting_message() {
        for mode in [ChartMode::Rate, ChartMode::Cumulative] {
            assert_eq!(chart_text(mode, 24, 184.0, &[]), ["Waiting for samples"]);
        }
    }
}
