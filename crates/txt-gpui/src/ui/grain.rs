use std::sync::{Arc, LazyLock};

use gpui::{Bounds, Corners, RenderImage, canvas, div, point, prelude::*, px, size};

use crate::theme::paper::{self, GrainSpec, PaperKind};

// tile 的物理边长。512 是放大镜下也看不出网格的临界值：
// 再小接缝容易认出来，再大首帧生成的耗时开始有感
const TILE: u32 = 512;
// 纤维条数。每条都很淡，凑起来才是"纸"，不是"划痕"
const FIBERS: usize = 96;

// 三张纸各一张 tile，第一次画到它时才生成
static TILES: LazyLock<[Arc<RenderImage>; 3]> =
    LazyLock::new(|| PaperKind::ALL.map(|kind| Arc::new(build(&paper::get(kind).grain))));

// 铺满父容器的纸纹层。必须 1:1 平铺：一旦拉伸，颗粒就被放大成斑块
pub fn paper_grain(kind: PaperKind) -> impl IntoElement {
    let tile = TILES[kind as usize].clone();

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .debug_selector(|| "paper-grain".into())
        .child(
            canvas(
                // 逻辑边长按屏幕缩放折算，让 tile 的每个像素正好落在一个物理像素上
                |_bounds, window, _cx| f32::from(px(TILE as f32 / window.scale_factor().max(0.5))),
                move |bounds, step, window, _cx| {
                    let left = f32::from(bounds.origin.x);
                    let top = f32::from(bounds.origin.y);
                    let right = left + f32::from(bounds.size.width);
                    let bottom = top + f32::from(bounds.size.height);

                    let mut y = top;
                    while y < bottom {
                        let mut x = left;
                        while x < right {
                            // bounds 给整块可见区，image_bounds 给这一格，越界部分由 gpui 自己裁
                            let _ = window.paint_image(
                                bounds,
                                Bounds {
                                    origin: point(px(x), px(y)),
                                    size: size(px(step), px(step)),
                                },
                                Corners::all(px(0.)),
                                tile.clone(),
                                0,
                                false,
                            );
                            x += step;
                        }
                        y += step;
                    }
                },
            )
            .size_full(),
        )
}

// 生成一张无缝的纸纹 tile：柔化噪声打底，再叠几缕纤维
fn build(spec: &GrainSpec) -> RenderImage {
    let len = (TILE * TILE) as usize;
    let mut buf = vec![0u8; len * 4];

    let mut rng = Rng::new(0x5eed_1234 ^ spec.dark);
    let mut raw = vec![0f32; len];
    for value in raw.iter_mut() {
        *value = rng.next_unit();
    }
    let grain = soften(&raw, TILE);

    let dark = rgb(spec.dark);
    let light = rgb(spec.light);
    for (index, value) in grain.iter().enumerate() {
        // 平滑会削方差，这里补回来，否则纸纹淡到看不见
        let n = ((value - 0.5) * 2. * 1.7).clamp(-1., 1.);
        let (color, alpha) = if n < 0. {
            (dark, -n * spec.dark_alpha)
        } else {
            (light, n * spec.light_alpha)
        };
        let offset = index * 4;
        buf[offset] = color[0];
        buf[offset + 1] = color[1];
        buf[offset + 2] = color[2];
        buf[offset + 3] = (alpha.clamp(0., 1.) * 255.) as u8;
    }

    paint_fibers(&mut buf, spec, &mut rng);

    let image = image::RgbaImage::from_raw(TILE, TILE, buf).expect("tile buffer size is fixed");
    RenderImage::new(vec![image::Frame::new(image)])
}

// 3×3 加权模糊，坐标按 tile 环绕，所以结果天然无缝
fn soften(source: &[f32], side: u32) -> Vec<f32> {
    let n = side as i32;
    let at = |x: i32, y: i32| source[(y.rem_euclid(n) * n + x.rem_euclid(n)) as usize];

    let mut out = vec![0f32; source.len()];
    for y in 0..n {
        for x in 0..n {
            let mut sum = 0.;
            let mut weight = 0.;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let w = if dx == 0 && dy == 0 { 4. } else { 1. };
                    sum += at(x + dx, y + dy) * w;
                    weight += w;
                }
            }
            out[(y * n + x) as usize] = sum / weight;
        }
    }
    out
}

// 纤维：短线段，方向偏水平（真实纸机的纤维不会乱走），两端淡出
fn paint_fibers(buf: &mut [u8], spec: &GrainSpec, rng: &mut Rng) {
    let side = TILE as f32;
    let dark = rgb(spec.dark);
    let light = rgb(spec.light);

    for _ in 0..FIBERS {
        let x0 = rng.next_unit() * side;
        let y0 = rng.next_unit() * side;
        // ±35°：有方向感，但不会像划痕
        let angle = (rng.next_unit() - 0.5) * 1.2;
        let length = 12. + rng.next_unit() * 54.;
        let color = if rng.next_unit() < 0.7 { dark } else { light };
        let alpha = spec.fiber * (0.35 + rng.next_unit() * 0.65);

        let dx = angle.cos();
        let dy = angle.sin();
        let mut t = 0.;
        while t < length {
            // 两端更淡，避免出现"一根线"的硬头
            let taper = (1. - (t / length - 0.5).abs() * 2.).max(0.);
            let x = (x0 + dx * t).rem_euclid(side) as u32;
            let y = (y0 + dy * t).rem_euclid(side) as u32;
            blend(buf, ((y * TILE + x) * 4) as usize, color, alpha * taper);
            t += 0.7;
        }
    }
}

// 把一层半透明色叠到已有像素上
fn blend(buf: &mut [u8], offset: usize, color: [u8; 3], alpha: f32) {
    let sa = alpha.clamp(0., 1.);
    if sa <= 0. {
        return;
    }
    let da = buf[offset + 3] as f32 / 255.;
    let out_a = sa + da * (1. - sa);
    if out_a <= 0. {
        return;
    }
    for channel in 0..3 {
        let src = color[channel] as f32;
        let dst = buf[offset + channel] as f32;
        buf[offset + channel] = ((src * sa + dst * da * (1. - sa)) / out_a) as u8;
    }
    buf[offset + 3] = (out_a * 255.) as u8;
}

fn rgb(hex: u32) -> [u8; 3] {
    [
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    ]
}

// 固定种子的 xorshift：纸纹必须每次启动都一样，否则同一本书两次打开像两张纸
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed | 1)
    }

    fn next_unit(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x as f32 / u32::MAX as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 纸纹必须是"有东西但不脏"：既不能全透明，也不能浓到盖住字
    #[gpui::test]
    fn tiles_are_faint_but_present(_cx: &mut gpui::TestAppContext) {
        for kind in PaperKind::ALL {
            let spec = paper::get(kind).grain;
            let image = build(&spec);
            let bytes = image.as_bytes(0).expect("single frame");

            let total = (TILE * TILE) as usize;
            let mut opaque = 0;
            let mut max_alpha = 0u8;
            for index in 0..total {
                let alpha = bytes[index * 4 + 3];
                if alpha > 0 {
                    opaque += 1;
                }
                max_alpha = max_alpha.max(alpha);
            }
            assert!(
                opaque * 100 / total > 50,
                "{} 的纸纹几乎没铺开：{}%",
                kind.code(),
                opaque * 100 / total
            );
            assert!(
                max_alpha < 48,
                "{} 的单点太浓（{}），会看出斑块",
                kind.code(),
                max_alpha
            );
            assert!(
                max_alpha > 6,
                "{} 的纸纹淡到看不见（{}）",
                kind.code(),
                max_alpha
            );
        }
    }

    // 同一套参数必须生成同一张图，否则纸纹每次启动都在变
    #[gpui::test]
    fn tiles_are_deterministic(_cx: &mut gpui::TestAppContext) {
        let spec = paper::get(PaperKind::Rice).grain;
        let first = build(&spec);
        let second = build(&spec);
        assert_eq!(first.as_bytes(0), second.as_bytes(0));
    }
}
