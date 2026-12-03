//! 玻璃语汇（打磨版）：沿圆角的高光带、四层阴影、跟随指针的镜面。

use std::f32::consts::TAU;

use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Shadow, Stroke, StrokeKind, Vec2};

/// 悬停过渡时长，单位秒。
pub const HOVER_TIME: f32 = 0.22;

/// 极光底：16x10 顶点网格，颜色由六个色团的高斯衰减叠加得到。
pub fn aurora(p: &Painter, rect: Rect, time: f32) {
    const COLS: usize = 16;
    const ROWS: usize = 10;
    const BASE: [f32; 3] = [233.0, 238.0, 247.0];

    struct Blob {
        cx: f32,
        cy: f32,
        radius: f32,
        rgb: [f32; 3],
        strength: f32,
        phase: f32,
        drift: f32,
    }

    let blobs = [
        Blob { cx: 0.06, cy: 0.00, radius: 0.52, rgb: [127.0, 230.0, 242.0], strength: 0.92, phase: 0.0, drift: 0.05 },
        Blob { cx: 0.96, cy: 0.02, radius: 0.50, rgb: [191.0, 169.0, 255.0], strength: 0.90, phase: 1.7, drift: 0.05 },
        Blob { cx: 0.02, cy: 1.02, radius: 0.54, rgb: [255.0, 192.0, 160.0], strength: 0.86, phase: 3.1, drift: 0.06 },
        Blob { cx: 0.98, cy: 1.00, radius: 0.50, rgb: [148.0, 190.0, 255.0], strength: 0.88, phase: 4.6, drift: 0.06 },
        Blob { cx: 0.46, cy: 0.18, radius: 0.34, rgb: [156.0, 247.0, 206.0], strength: 0.55, phase: 2.2, drift: 0.04 },
        Blob { cx: 0.30, cy: 0.92, radius: 0.30, rgb: [255.0, 179.0, 217.0], strength: 0.48, phase: 5.5, drift: 0.05 },
    ];

    let mut mesh = Mesh::default();

    for row in 0..=ROWS {
        for col in 0..=COLS {
            let u = col as f32 / COLS as f32;
            let v = row as f32 / ROWS as f32;
            let mut rgb = BASE;

            for b in &blobs {
                let cx = b.cx + (time * 0.10 + b.phase).sin() * b.drift;
                let cy = b.cy + (time * 0.08 + b.phase * 1.7).cos() * b.drift;
                let d2 = (u - cx).powi(2) + (v - cy).powi(2);
                let w = (-d2 / (b.radius * b.radius)).exp() * b.strength;
                for k in 0..3 {
                    rgb[k] += w * (b.rgb[k] - BASE[k]);
                }
            }

            let color = Color32::from_rgb(
                rgb[0].clamp(0.0, 255.0) as u8,
                rgb[1].clamp(0.0, 255.0) as u8,
                rgb[2].clamp(0.0, 255.0) as u8,
            );
            let pos = rect.min + Vec2::new(u * rect.width(), v * rect.height());
            mesh.colored_vertex(pos, color);
        }
    }

    for row in 0..ROWS {
        for col in 0..COLS {
            let i = (row * (COLS + 1) + col) as u32;
            let next_row = i + (COLS + 1) as u32;
            mesh.add_triangle(i, i + 1, next_row);
            mesh.add_triangle(i + 1, next_row + 1, next_row);
        }
    }

    p.add(Shape::mesh(mesh));
}

/// 圆角矩形在横坐标 x 处的上边界（`from_top`）或下边界。
/// 圆角区用圆弧补，直边区直接取边线。
fn rounded_side_y(rect: Rect, radius: f32, x: f32, from_top: bool) -> f32 {
    let left = rect.left() + radius;
    let right = rect.right() - radius;
    let dx = if x < left {
        left - x
    } else if x > right {
        x - right
    } else {
        0.0
    };
    let d = (radius * radius - dx * dx).max(0.0).sqrt();
    if from_top {
        rect.top() + radius - d
    } else {
        rect.bottom() - radius + d
    }
}

/// 贴着某条边的一条渐变带：贴边处不透明，往内线性淡出到全透明。
/// 采样点跟着圆角走，所以不会有"一条直线切过圆角"的毛刺。
pub fn edge_band(p: &Painter, rect: Rect, radius: u8, height: f32, color: Color32, from_top: bool) {
    const N: usize = 32;
    let rc = radius as f32;
    let inward = if from_top { 1.0 } else { -1.0 };

    let mut mesh = Mesh::default();
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let x = rect.left() + t * rect.width();
        let y = rounded_side_y(rect, rc, x, from_top);
        let inner = if from_top {
            (y + height).min(rect.bottom())
        } else {
            (y - height).max(rect.top())
        };
        mesh.colored_vertex(Pos2::new(x, y + inward * 0.3), color);
        mesh.colored_vertex(Pos2::new(x, inner), Color32::TRANSPARENT);
    }

    for i in 0..N as u32 {
        let a = i * 2;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
    p.add(Shape::mesh(mesh));
}

/// 两个不透明颜色的线性混合。
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let k = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()))
}

/// 按比例压暗一个颜色。
pub fn darken(c: Color32, k: f32) -> Color32 {
    Color32::from_rgb(
        (c.r() as f32 * k) as u8,
        (c.g() as f32 * k) as u8,
        (c.b() as f32 * k) as u8,
    )
}

/// 一张彩色玻璃卡：四层阴影 → 底色 → 顶部高光 → 底部压暗 → 包边。
pub fn card(p: &Painter, rect: Rect, radius: u8, fill: Color32, tint: Color32, hover: f32) {
    // 远场：大模糊低不透明度，负责"浮起来"
    p.add(
        Shadow {
            offset: [0, (20.0 + 10.0 * hover) as i8],
            blur: (54.0 + 16.0 * hover) as u8,
            spread: 2,
            color: Color32::from_rgba_unmultiplied(28, 32, 48, (16.0 + 12.0 * hover) as u8),
        }
        .as_shape(rect, radius),
    );
    // 中景：填补远场与接触阴影之间的断层
    p.add(
        Shadow {
            offset: [0, (7.0 + 6.0 * hover) as i8],
            blur: (16.0 + 10.0 * hover) as u8,
            spread: 1,
            color: Color32::from_rgba_unmultiplied(24, 28, 44, (24.0 + 14.0 * hover) as u8),
        }
        .as_shape(rect, radius),
    );
    // 接触：贴着下沿的一小片暗，给卡片"重量"
    p.add(
        Shadow {
            offset: [0, 1],
            blur: 5,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(18, 22, 38, 30),
        }
        .as_shape(rect, radius),
    );
    // 卡片自色的辉光：模拟光从彩色玻璃里透出来
    p.add(
        Shadow {
            offset: [0, (14.0 + 8.0 * hover) as i8],
            blur: (40.0 + 18.0 * hover) as u8,
            spread: 3,
            color: Color32::from_rgba_unmultiplied(
                tint.r(),
                tint.g(),
                tint.b(),
                (34.0 + 40.0 * hover) as u8,
            ),
        }
        .as_shape(rect, radius),
    );

    p.rect_filled(rect, radius, fill);

    edge_band(
        p,
        rect,
        radius,
        52.0,
        Color32::from_white_alpha((74.0 + 30.0 * hover) as u8),
        true,
    );
    edge_band(
        p,
        rect,
        radius,
        34.0,
        Color32::from_rgba_unmultiplied(46, 50, 66, 16),
        false,
    );

    p.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha((146.0 + 46.0 * hover) as u8)),
        StrokeKind::Inside,
    );
}

/// 玻璃按钮：实色底 + 顶部高光 + 包边，悬停靠 `hover` 提亮。
pub fn button(p: &Painter, rect: Rect, radius: u8, fill: Color32, hover: f32) {
    p.rect_filled(rect, radius, fill);
    edge_band(
        p,
        rect,
        radius,
        rect.height() * 0.55,
        Color32::from_white_alpha((70.0 + 34.0 * hover) as u8),
        true,
    );
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha((120.0 + 40.0 * hover) as u8)),
        StrokeKind::Inside,
    );
}

/// 指针跟随的镜面高光：径向渐变用三角扇画，中心亮、边缘透明。
/// 调用方负责把 painter 裁剪到卡片范围内。
pub fn specular(p: &Painter, center: Pos2, radius: f32, color: Color32) {
    const SEG: usize = 28;

    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..=SEG {
        let angle = i as f32 / SEG as f32 * TAU;
        let edge = center + Vec2::new(angle.cos(), angle.sin()) * radius;
        mesh.colored_vertex(edge, Color32::TRANSPARENT);
    }
    for i in 0..SEG {
        mesh.add_triangle(0, i as u32 + 1, i as u32 + 2);
    }
    p.add(Shape::mesh(mesh));
}

/// 图标底：压暗底色 + 顶部高光 + 底部压暗 + 包边，靠分层堆出渐变感。
pub fn icon(p: &Painter, rect: Rect, radius: u8, color: Color32, hover: f32) {
    p.rect_filled(rect, radius, darken(color, 0.88));
    edge_band(
        p,
        rect,
        radius,
        rect.height() * 0.62,
        Color32::from_white_alpha((72.0 + 18.0 * hover) as u8),
        true,
    );
    edge_band(
        p,
        rect,
        radius,
        rect.height() * 0.30,
        Color32::from_rgba_unmultiplied(20, 24, 40, 26),
        false,
    );
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha(150)),
        StrokeKind::Inside,
    );
}

/// 尘埃粒子。用确定性的整数哈希，避免每帧重新取随机数。
pub fn dust(p: &Painter, rect: Rect, time: f32, count: u32) {
    let palette = [
        Color32::from_rgb(255, 255, 255),
        Color32::from_rgb(150, 232, 240),
        Color32::from_rgb(196, 182, 255),
        Color32::from_rgb(255, 203, 178),
    ];

    for i in 0..count {
        let seed = hash(i);
        let x = rect.left() + seed * rect.width();
        let speed = 6.0 + hash(i ^ 0x5555) * 14.0;
        let y = (seed * rect.height() - time * speed).rem_euclid(rect.height()) + rect.top();
        let pulse = (time * 1.2 + seed * TAU).sin() * 0.35 + 0.65;
        let alpha = (40.0 + 150.0 * pulse * hash(i ^ 0xAAAA)).min(255.0) as u8;
        let radius = 1.0 + hash(i ^ 0x3333) * 2.2;
        let color = palette[i as usize % palette.len()];

        p.circle_filled(
            Pos2::new(x, y),
            radius,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
    }
}

fn hash(i: u32) -> f32 {
    let mut h = i.wrapping_mul(2_654_435_761) ^ 0x27d4_eb2d;
    h ^= h >> 15;
    h = h.wrapping_mul(2_246_822_519);
    h ^= h >> 13;
    (h % 1000) as f32 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_stays_in_unit_range() {
        for i in 0..200u32 {
            let v = hash(i);
            assert!((0.0..=1.0).contains(&v), "hash({i}) = {v}");
        }
    }

    #[test]
    fn rounded_side_hugs_the_corner_arc() {
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(100.0, 60.0));
        // 最左端必须正好落在左上圆角的九十度位置
        assert!((rounded_side_y(rect, 20.0, 0.0, true) - 20.0).abs() < 1e-5);
        // 直边区取上边线
        assert!((rounded_side_y(rect, 20.0, 50.0, true) - 0.0).abs() < 1e-5);
        // 对称性
        assert!(
            (rounded_side_y(rect, 20.0, 0.0, true) - rounded_side_y(rect, 20.0, 100.0, true)).abs()
                < 1e-5
        );
    }

    #[test]
    fn mix_endpoints_are_exact() {
        let white = Color32::from_rgb(255, 255, 255);
        let black = Color32::from_rgb(0, 0, 0);
        assert_eq!(mix(white, black, 0.0), white);
        assert_eq!(mix(white, black, 1.0), black);
    }
}
