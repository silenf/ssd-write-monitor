use super::{alpha, P};
use eframe::egui::{self, Color32, ColorImage, Id, Pos2, Rect, TextureHandle, TextureOptions};
use eframe::epaint::{Mesh, RectShape, Vertex, WHITE_UV};

// Diffuse light swatches across the window, from the graphite and copper
// header through the teal middle to the unlit lower quarter.
#[rustfmt::skip]
const LIGHTS: [[u32; 9]; 7] = [
    [0x080d13, 0x0d1117, 0x191a22, 0x262228, 0x3c322e, 0x694b34, 0x633719, 0x492313, 0x2a1613],
    [0x0a0f15, 0x0e1319, 0x1b2228, 0x2c3639, 0x504e48, 0x765b39, 0x693d1e, 0x492612, 0x2e1911],
    [0x090f16, 0x0c151c, 0x182b31, 0x213d40, 0x3d4c44, 0x5e4e35, 0x573d1c, 0x422c1a, 0x2b1a10],
    [0x070e16, 0x0d151c, 0x11262d, 0x20383c, 0x384442, 0x444230, 0x3b3227, 0x2e281e, 0x1b1513],
    [0x040d16, 0x0a131b, 0x0b1e26, 0x192b30, 0x253135, 0x282b2d, 0x202224, 0x15161b, 0x00070f],
    [0x020913, 0x040d16, 0x061119, 0x0a141c, 0x10171d, 0x0b1118, 0x00070f, 0x00070f, 0x00070f],
    [0x00070f; 9],
];

// Separable Gaussian blur. The light sources stay in normalized coordinates,
// so resizing or scrolling never requires another blur or GPU upload.
fn weights<const N: usize>(position: f32) -> [f32; N] {
    let w = std::array::from_fn(|i| (-0.5 * ((position - i as f32) / 0.60).powi(2)).exp());
    let sum = w.iter().sum::<f32>();
    w.map(|v| v / sum)
}

fn light_field() -> ColorImage {
    const WIDTH: usize = 224;
    const HEIGHT: usize = 160;
    let mut image = ColorImage::new([WIDTH, HEIGHT], P.canvas);
    for x in 0..WIDTH {
        let wx = weights::<9>(x as f32 * 8.0 / (WIDTH - 1) as f32);
        let rows = LIGHTS.map(|row| {
            [16, 8, 0].map(|shift| {
                row.iter()
                    .zip(wx)
                    .map(|(rgb, w)| ((rgb >> shift) & 255u32) as f32 * w)
                    .sum::<f32>()
            })
        });
        for y in 0..HEIGHT * 7 / 8 {
            let wy = weights::<7>(y as f32 * 8.0 / (HEIGHT - 1) as f32);
            let [r, g, b] = [0, 1, 2].map(|c| {
                rows.iter()
                    .zip(wy)
                    .map(|(row, w)| row[c] * w)
                    .sum::<f32>()
                    .round() as u8
            });
            image[(x, y)] = Color32::from_rgb(r, g, b);
        }
    }
    image
}

fn light(ctx: &egui::Context) -> TextureHandle {
    let key = Id::new("diffuse-window-light");
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(key)) {
        return texture;
    }
    let texture = ctx.load_texture("window-light", light_field(), TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(key, texture.clone()));
    texture
}

pub fn paint(ctx: &egui::Context, sidebar: f32) {
    let screen = ctx.screen_rect();
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.image(
        light(ctx).id(),
        screen,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    // The fine grid fades out before the plot. Draw it in a single mesh.
    let mut grid = Mesh::default();
    let origin = screen.min + egui::vec2(sidebar, 0.0);
    let depth = screen.height() * 0.44;
    let step = (screen.width() / 36.0).clamp(32.0, 52.0);
    let mut line = |rect: Rect| {
        let base = grid.vertices.len() as u32;
        for pos in [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ] {
            let strength = 7.0 * (1.0 - (pos.y - origin.y) / depth.max(1.0)).clamp(0.0, 1.0);
            grid.vertices.push(Vertex {
                pos,
                uv: WHITE_UV,
                color: alpha(Color32::WHITE, strength.round() as u8),
            });
        }
        grid.add_triangle(base, base + 1, base + 2);
        grid.add_triangle(base, base + 2, base + 3);
    };
    for i in 1..=(screen.width() / step) as usize {
        line(Rect::from_min_size(
            origin + egui::vec2(step * i as f32, 0.0),
            egui::vec2(0.8, depth),
        ));
    }
    for i in 0..=(depth / step) as usize {
        line(Rect::from_min_size(
            origin + egui::vec2(0.0, step * (i as f32 + 0.32)),
            egui::vec2(screen.width(), 0.8),
        ));
    }
    painter.add(grid);
}

/// Re-sample the diffuse layer inside glass, softening the grain and grid
/// underneath without blurring text, icons, or the graph itself.
pub fn frost(ctx: &egui::Context, rect: Rect, radius: u8) -> RectShape {
    let screen = ctx.screen_rect();
    let uv = Rect::from_min_max(
        ((rect.min - screen.min) / screen.size()).to_pos2(),
        ((rect.max - screen.min) / screen.size()).to_pos2(),
    );
    RectShape::filled(rect, radius, alpha(Color32::WHITE, 94)).with_texture(light(ctx).id(), uv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighting_fades_from_copper_and_teal_to_navy() {
        let light = light_field();
        let sample = |u: f32, v: f32| {
            light[(
                (u * light.width() as f32) as usize,
                (v * light.height() as f32) as usize,
            )]
        };
        let warm = sample(0.68, 0.10);
        let cool = sample(0.30, 0.29);
        assert!(warm.r() > 88 && warm.g() > 60 && warm.b() < 55);
        assert!(cool.b() > cool.r() + 12 && cool.g() > 36);
        for u in [0.05, 0.5, 0.95] {
            assert_eq!(sample(u, 0.95), P.canvas);
        }
    }
}
