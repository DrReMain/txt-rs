//! 书库视图：网格几何、卡片、空态。

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};

use crate::glass;
use crate::theme::Theme;

/// 卡片最小宽度。列数按可用宽度均分，实际宽度可能比这个大。
pub const CARD_MIN_W: f32 = 300.0;
pub const CARD_H: f32 = 150.0;
pub const GAP: f32 = 22.0;
/// 内容区左右留白。
pub const PAD: f32 = 40.0;

/// 网格几何。
pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    pub card_w: f32,
    /// 网格总高度，用于算滚动范围。
    pub height: f32,
}

impl Grid {
    pub fn rect_of(&self, area: Rect, index: usize) -> Rect {
        let col = index % self.cols;
        let row = index / self.cols;
        let x = area.left() + col as f32 * (self.card_w + GAP);
        let y = area.top() + row as f32 * (CARD_H + GAP);
        Rect::from_min_size(Pos2::new(x, y), Vec2::new(self.card_w, CARD_H))
    }
}

pub fn grid_of(area: Rect, count: usize) -> Grid {
    let cols = ((area.width() + GAP) / (CARD_MIN_W + GAP))
        .floor()
        .max(1.0) as usize;
    let card_w = ((area.width() - GAP * (cols as f32 - 1.0)) / cols as f32).max(80.0);
    let rows = count.div_ceil(cols);
    let height = if rows == 0 {
        0.0
    } else {
        rows as f32 * CARD_H + (rows as f32 - 1.0) * GAP
    };

    Grid {
        cols,
        rows,
        card_w,
        height,
    }
}

/// 字节数的短写法，用于卡片副标题。
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;

    let value = bytes as f64;
    if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.0} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_meta(chapters: u32, bytes: u64) -> String {
    format!("{chapters} 章 · {}", format_bytes(bytes))
}

/// 卡片右下角的"读到哪里"。只给相对时间，不引时区库：差得远就只说天数。
pub fn format_age(updated_at: i64, now: i64) -> Option<String> {
    if updated_at <= 0 {
        return None;
    }
    let elapsed = (now - updated_at).max(0);

    let text = if elapsed < 60 {
        "刚刚".to_owned()
    } else if elapsed < 3600 {
        format!("{} 分钟前", elapsed / 60)
    } else if elapsed < 86_400 {
        format!("{} 小时前", elapsed / 3600)
    } else if elapsed < 86_400 * 30 {
        format!("{} 天前", elapsed / 86_400)
    } else if elapsed < 86_400 * 365 {
        format!("{} 个月前", elapsed / (86_400 * 30))
    } else {
        format!("{} 年前", elapsed / (86_400 * 365))
    };

    Some(text)
}

/// 导入结束时那句汇总，只写非零的部分。
pub fn format_import_summary(imported: usize, duplicated: usize, failed: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    if imported > 0 {
        parts.push(format!("导入 {imported} 本"));
    }
    if duplicated > 0 {
        parts.push(format!("{duplicated} 本已存在"));
    }
    if failed > 0 {
        parts.push(format!("{failed} 个失败"));
    }

    if parts.is_empty() {
        "没有可导入的文件".to_owned()
    } else {
        parts.join("，")
    }
}

/// 导入进行中的小面板：一条来回扫动的进度线（`txt_store` 没有中间进度回调，
/// 这里只表示"还在跑"，不假装知道百分比）。
pub fn draw_import(p: &Painter, theme: &Theme, area: Rect, done: usize, total: usize, time: f32) {
    let plate = Rect::from_center_size(
        Pos2::new(area.center().x, area.bottom() - 84.0),
        Vec2::new(248.0, 52.0),
    );
    glass::card(
        p,
        plate,
        theme.radius_ctl,
        Color32::from_white_alpha(234),
        theme.accent_deep,
        0.0,
    );

    p.text(
        Pos2::new(plate.left() + 18.0, plate.top() + 11.0),
        Align2::LEFT_TOP,
        "正在导入",
        FontId::proportional(theme.cap + 1.0),
        theme.ink2,
    );
    p.text(
        Pos2::new(plate.right() - 18.0, plate.top() + 11.0),
        Align2::RIGHT_TOP,
        format!("{done} / {total}"),
        FontId::proportional(theme.cap + 1.0),
        theme.ink,
    );

    let track = Rect::from_min_size(
        Pos2::new(plate.left() + 18.0, plate.bottom() - 16.0),
        Vec2::new(plate.width() - 36.0, 3.0),
    );
    p.rect_filled(
        track,
        1.5,
        Color32::from_rgba_unmultiplied(
            theme.accent.r(),
            theme.accent.g(),
            theme.accent.b(),
            28,
        ),
    );

    let segment = 64.0_f32.min(track.width());
    let phase = (time * 0.8).fract();
    let x = track.left() + phase * (track.width() - segment);
    p.rect_filled(
        Rect::from_min_size(Pos2::new(x, track.top()), Vec2::new(segment, track.height())),
        1.5,
        theme.accent,
    );
}

/// 卡片右下角那截小字：进度与"多久以前"，有什么写什么。`percent` 传 0..=1 的分数。
pub fn format_note(percent: Option<f32>, age: Option<&str>) -> Option<String> {
    let percent = percent.map(|percent| format!("{:.0}%", percent * 100.0));
    match (percent, age) {
        (Some(p), Some(a)) => Some(format!("{p} · {a}")),
        (Some(p), None) => Some(p),
        (None, Some(a)) => Some(a.to_owned()),
        (None, None) => None,
    }
}

const PALETTE: [(u8, u8, u8); 6] = [
    (0x2E, 0x9D, 0xF5),
    (0x8E, 0x7B, 0xFF),
    (0xFF, 0x8E, 0x7A),
    (0x3F, 0xCB, 0x8A),
    (0xFF, 0xB8, 0x4F),
    (0xE8, 0x79, 0xC0),
];

/// 书名颜色由 `BookId` 决定，同一本书永远同一色。
pub fn palette_of(id: &str) -> Color32 {
    let mut hash: u32 = 0;
    for byte in id.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(byte as u32);
    }
    let (r, g, b) = PALETTE[hash as usize % PALETTE.len()];
    Color32::from_rgb(r, g, b)
}

/// 卡片右上角的删除钮。一直给它留位置，按钮只在悬停或选中时显形。
pub fn delete_rect(card: Rect) -> Rect {
    Rect::from_center_size(
        Pos2::new(card.right() - 24.0, card.top() + 24.0),
        Vec2::splat(24.0),
    )
}

/// 一张卡要显示的全部内容。
pub struct CardView<'a> {
    pub title: &'a str,
    pub meta: &'a str,
    /// 右下角小字（进度 + 多久以前），没有读过就是 None
    pub note: Option<&'a str>,
    /// 全书进度 0..=1，用来画卡片底部那条细线；没读过不画
    pub percent: Option<f32>,
    pub tint: Color32,
    pub hover: f32,
    pub selected: bool,
    /// 删除钮显不显形（悬停卡片或已被选中）
    pub deletable: bool,
    /// 指针正压在删除钮上
    pub delete_hot: bool,
}

pub fn draw_card(p: &Painter, theme: &Theme, rect: Rect, view: &CardView<'_>) {
    let CardView {
        title,
        meta,
        note,
        percent,
        tint,
        hover,
        selected,
        deletable,
        delete_hot,
    } = *view;

    let fill = {
        let c = glass::mix(Color32::WHITE, tint, 0.10);
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 232)
    };

    glass::card(p, rect, theme.radius_card, fill, tint, hover);

    let icon = Rect::from_min_size(rect.min + Vec2::new(16.0, 16.0), Vec2::splat(38.0));
    glass::icon(p, icon, 11, tint, hover);
    p.text(
        icon.center(),
        Align2::CENTER_CENTER,
        "书",
        FontId::proportional(15.0),
        Color32::WHITE,
    );

    p.text(
        Pos2::new(rect.left() + 16.0, rect.top() + 62.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(theme.lead + 2.0),
        theme.ink,
    );
    p.text(
        Pos2::new(rect.left() + 16.0, rect.bottom() - 34.0),
        Align2::LEFT_TOP,
        meta,
        FontId::proportional(theme.cap + 1.0),
        theme.ink2,
    );

    // 进度条压在卡片底边上方，比副标题再低一档，不和文字抢位置
    if let Some(percent) = percent {
        let track = Rect::from_min_size(
            Pos2::new(rect.left() + 16.0, rect.bottom() - 16.0),
            Vec2::new(rect.width() - 32.0, 3.0),
        );
        p.rect_filled(track, 1.5, Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 38));
        let filled = (track.width() * percent.clamp(0.0, 1.0)).max(0.0);
        if filled > 0.0 {
            p.rect_filled(
                Rect::from_min_size(track.min, Vec2::new(filled, track.height())),
                1.5,
                tint,
            );
        }
    }

    if let Some(note) = note {
        p.text(
            Pos2::new(rect.right() - 16.0, rect.bottom() - 34.0),
            Align2::RIGHT_TOP,
            note,
            FontId::proportional(theme.cap + 1.0),
            theme.ink3,
        );
    }

    if selected {
        p.rect_filled(
            rect,
            theme.radius_card,
            Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 26),
        );
        p.rect_stroke(
            rect,
            theme.radius_card,
            eframe::egui::Stroke::new(2.0, theme.accent),
            eframe::egui::StrokeKind::Inside,
        );
    }

    if deletable {
        let button = delete_rect(rect);
        let (plate, ink) = if delete_hot {
            (theme.danger, Color32::WHITE)
        } else {
            (Color32::from_white_alpha(196), theme.ink3)
        };
        p.circle_filled(button.center(), 12.0, plate);
        p.text(
            button.center(),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(15.0),
            ink,
        );
    }
}

/// 删除确认面板里两个按钮的位置。
pub struct ConfirmRects {
    pub panel: Rect,
    pub cancel: Rect,
    pub confirm: Rect,
}

/// 画"删 N 本"的确认面板。压在书库上，必须先点按钮才真的删。
pub fn draw_confirm(p: &Painter, theme: &Theme, area: Rect, count: usize) -> ConfirmRects {
    // 压暗背景，让注意力落到面板上
    p.rect_filled(area, 0, Color32::from_rgba_unmultiplied(18, 20, 30, 92));

    let panel = Rect::from_center_size(
        area.center(),
        Vec2::new(380.0_f32.min(area.width() - 48.0), 186.0),
    );
    glass::card(
        p,
        panel,
        theme.radius_panel,
        Color32::from_white_alpha(248),
        theme.danger,
        0.0,
    );

    p.text(
        Pos2::new(panel.center().x, panel.top() + 30.0),
        Align2::CENTER_TOP,
        format!("删除 {count} 本书？"),
        FontId::proportional(theme.lead + 4.0),
        theme.ink,
    );
    p.text(
        Pos2::new(panel.center().x, panel.top() + 68.0),
        Align2::CENTER_TOP,
        "只删书库里的副本，不会动你原来的文件",
        FontId::proportional(theme.cap + 1.0),
        theme.ink2,
    );
    p.text(
        Pos2::new(panel.center().x, panel.top() + 90.0),
        Align2::CENTER_TOP,
        "删掉以后要重新导入才能读",
        FontId::proportional(theme.cap + 1.0),
        theme.ink3,
    );

    let size = Vec2::new(112.0, 38.0);
    let gap = 14.0;
    let y = panel.bottom() - 30.0 - size.y / 2.0;
    let cancel = Rect::from_min_size(
        Pos2::new(panel.center().x - gap / 2.0 - size.x, y),
        size,
    );
    let confirm = Rect::from_min_size(Pos2::new(panel.center().x + gap / 2.0, y), size);

    glass::button(p, cancel, theme.radius_ctl, theme.ink3, 0.0);
    p.text(
        cancel.center(),
        Align2::CENTER_CENTER,
        "取消",
        FontId::proportional(theme.body),
        Color32::WHITE,
    );

    glass::button(p, confirm, theme.radius_ctl, theme.danger, 0.0);
    p.text(
        confirm.center(),
        Align2::CENTER_CENTER,
        "删除",
        FontId::proportional(theme.body),
        Color32::WHITE,
    );

    ConfirmRects {
        panel,
        cancel,
        confirm,
    }
}

/// 画空态面板，返回其中"选择文件"按钮的矩形，供调用方做点击判定。
pub fn draw_empty(p: &Painter, theme: &Theme, area: Rect) -> Rect {
    let panel = Rect::from_center_size(
        area.center(),
        Vec2::new(420.0_f32.min(area.width()), 268.0_f32.min(area.height())),
    );

    glass::card(
        p,
        panel,
        theme.radius_panel,
        Color32::from_white_alpha(224),
        theme.accent,
        0.0,
    );

    let icon = Rect::from_center_size(
        Pos2::new(panel.center().x, panel.top() + 52.0),
        Vec2::splat(52.0),
    );
    glass::icon(p, icon, 16, theme.accent, 0.0);
    p.text(
        icon.center(),
        Align2::CENTER_CENTER,
        "书",
        FontId::proportional(20.0),
        Color32::WHITE,
    );

    p.text(
        Pos2::new(panel.center().x, panel.top() + 92.0),
        Align2::CENTER_TOP,
        "书库还是空的",
        FontId::proportional(theme.lead + 5.0),
        theme.ink,
    );
    p.text(
        Pos2::new(panel.center().x, panel.top() + 126.0),
        Align2::CENTER_TOP,
        "把 .txt 拖进这个窗口，或者点下面的按钮选文件",
        FontId::proportional(theme.cap + 2.0),
        theme.ink2,
    );

    let button = Rect::from_center_size(
        Pos2::new(panel.center().x, panel.bottom() - 44.0),
        Vec2::new(128.0, 36.0),
    );
    glass::button(p, button, theme.radius_ctl, theme.accent, 0.0);
    p.text(
        button.center(),
        Align2::CENTER_CENTER,
        "选择文件",
        FontId::proportional(theme.body),
        Color32::WHITE,
    );

    button
}

/// 底部一条提示（导入结果、清单修复等），返回它的高度。
pub fn draw_toast(p: &Painter, theme: &Theme, area: Rect, text: &str) -> f32 {
    let galley_width = (text.chars().count() as f32 * theme.body * 0.62 + 40.0).max(160.0);
    let rect = Rect::from_center_size(
        Pos2::new(area.center().x, area.bottom() - 24.0),
        Vec2::new(galley_width.min(area.width()), 34.0),
    );

    glass::card(
        p,
        rect,
        theme.radius_ctl,
        Color32::from_white_alpha(214),
        theme.accent_deep,
        0.0,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(theme.cap + 1.0),
        theme.ink,
    );

    rect.height()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: f32) -> Rect {
        Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(width, 600.0))
    }

    /// 正好放得下 n 列的宽度。
    fn width_for(n: usize) -> f32 {
        CARD_MIN_W * n as f32 + GAP * (n as f32 - 1.0)
    }

    #[test]
    fn columns_follow_the_width() {
        assert_eq!(grid_of(area(width_for(1)), 1).cols, 1);
        assert_eq!(grid_of(area(width_for(2)), 1).cols, 2);
        assert_eq!(grid_of(area(width_for(4)), 1).cols, 4);
        assert_eq!(grid_of(area(200.0), 1).cols, 1, "窄到放不下一列也要留一列");
    }

    #[test]
    fn rows_cover_every_book() {
        let grid = grid_of(area(width_for(4)), 9);
        assert_eq!(grid.cols, 4);
        assert_eq!(grid.rows, 3);
        assert_eq!(grid_of(area(width_for(4)), 0).rows, 0);
        assert_eq!(grid_of(area(width_for(4)), 0).height, 0.0);
    }

    #[test]
    fn cards_are_laid_out_left_to_right() {
        let area = area(width_for(4));
        let grid = grid_of(area, 9);
        let first = grid.rect_of(area, 0);
        let second = grid.rect_of(area, 1);
        let wrap = grid.rect_of(area, 4);

        assert!((second.left() - first.right() - GAP).abs() < 1e-4);
        assert!((wrap.top() - first.bottom() - GAP).abs() < 1e-4);
        assert!((wrap.left() - first.left()).abs() < 1e-4);
    }

    #[test]
    fn byte_sizes_read_naturally() {
        assert_eq!(format_bytes(900), "900 B");
        assert_eq!(format_bytes(1024 * 40), "40 KB");
        assert_eq!(format_bytes(1_086_400), "1.0 MB");
        assert_eq!(format_bytes(11_000_000), "10.5 MB");
        assert_eq!(format_bytes(0), "0 B");
    }

    #[test]
    fn meta_line_joins_chapters_and_size() {
        assert_eq!(format_meta(120, 1_086_400), "120 章 · 1.0 MB");
    }

    #[test]
    fn delete_button_sits_inside_the_card() {
        let area = area(width_for(2));
        let grid = grid_of(area, 4);
        let card = grid.rect_of(area, 0);
        let button = delete_rect(card);

        assert!(card.contains_rect(button), "删除钮必须落在卡片里");
        assert!(card.center().x < button.center().x, "删除钮在右上角");
        assert!(button.center().y < card.center().y);
        // 也不能压住左上角的图标
        let icon = Rect::from_min_size(card.min + Vec2::new(16.0, 16.0), Vec2::splat(38.0));
        assert!(!icon.intersects(button));
    }

    #[test]
    fn age_reads_in_natural_steps() {
        let now = 1_767_200_000;
        assert!(format_age(0, now).is_none(), "没记过时间就不显示");
        assert_eq!(format_age(now - 20, now).as_deref(), Some("刚刚"));
        assert_eq!(format_age(now - 600, now).as_deref(), Some("10 分钟前"));
        assert_eq!(format_age(now - 7200, now).as_deref(), Some("2 小时前"));
        assert_eq!(format_age(now - 86_400 * 3, now).as_deref(), Some("3 天前"));
        assert_eq!(
            format_age(now - 86_400 * 90, now).as_deref(),
            Some("3 个月前")
        );
        // 时钟被往回拨也不能出现负数
        assert_eq!(format_age(now + 500, now).as_deref(), Some("刚刚"));
    }

    #[test]
    fn note_joins_percent_and_age() {
        assert!(format_note(None, None).is_none());
        assert_eq!(format_note(Some(0.63), None).as_deref(), Some("63%"));
        assert_eq!(format_note(None, Some("刚刚")).as_deref(), Some("刚刚"));
        assert_eq!(
            format_note(Some(0.05), Some("2 小时前")).as_deref(),
            Some("5% · 2 小时前")
        );
    }

    #[test]
    fn import_summary_only_mentions_non_zero_parts() {
        assert_eq!(format_import_summary(3, 0, 0), "导入 3 本");
        assert_eq!(format_import_summary(0, 2, 0), "2 本已存在");
        assert_eq!(format_import_summary(0, 0, 4), "4 个失败");
        assert_eq!(format_import_summary(2, 1, 3), "导入 2 本，1 本已存在，3 个失败");
        assert_eq!(format_import_summary(0, 0, 0), "没有可导入的文件");
    }

    #[test]
    fn palette_is_stable_and_bounded() {        let id = "0123456789abcdef-9c4";
        let first = palette_of(id);
        assert_eq!(first, palette_of(id));
        assert!(PALETTE.iter().any(|(r, g, b)| Color32::from_rgb(*r, *g, *b) == first));
    }
}
