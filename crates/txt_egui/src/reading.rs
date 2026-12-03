use eframe::egui::{
    Align2, Color32, Event, FontFamily, FontId, Key, Mesh, Painter, Pos2, Rect, Stroke, pos2, vec2,
};
use eframe::egui::epaint::Shadow;

use crate::glass;
use crate::reader::Reader;
use crate::theme::ReadingStyle;

/// 正文列最大宽。超过就留白，不越拉越长。
const COLUMN_MAX: f32 = 660.0;
/// 正文列与窗口边的最小留白。
const SIDE_MIN: f32 = 40.0;
/// 正文列的顶部留白，给章首的标题块和呼吸感。
const TOP_PAD: f32 = 96.0;
/// 底部给控制条留的高度。
const BOTTOM_PAD: f32 = 96.0;
/// 控制条离窗口边与上下的距离。
const BAR_MARGIN: f32 = 22.0;
const BAR_TOP_Y: f32 = 18.0;
const BAR_TOP_H: f32 = 54.0;
const BAR_BOTTOM_H: f32 = 64.0;
const BAR_RADIUS: u8 = 18;
/// 目录侧栏宽、行高、表头高度。
const TOC_W: f32 = 300.0;
const TOC_ROW_H: f32 = 46.0;
const TOC_HEAD_H: f32 = 44.0;
/// 翻页动画时长（秒）。超过这个时长就当作没在动，省得一直重绘。
const TURN_SECONDS: f64 = 0.26;

/// 点击落在哪个热区。横向三分：左翻页、中出控制区、右翻页。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Prev,
    Next,
    Chrome,
}

pub fn hit(rect: Rect, pos: Pos2) -> Hit {
    let third = rect.width() / 3.0;
    if pos.x <= rect.left() + third {
        Hit::Prev
    } else if pos.x >= rect.right() - third {
        Hit::Next
    } else {
        Hit::Chrome
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Back,
    Style(usize),
    Jump(usize),
    Size(f32),
}

/// 可选的三个字号。小、中、大，差别要看得出来但不夸张。
pub const FONT_SIZES: [f32; 3] = [16.0, 18.0, 21.0];

/// 一次翻页动画的现场。只记“从哪一页来、往哪边翻”，页面内容由 `Reader` 现成排出来。
struct Turn {
    chapter: usize,
    from_page: usize,
    /// 翻页方向：-1 = 往前翻（新页从上方进），1 = 往后翻（新页从下方进）
    dir: f32,
    start: f64,
}

impl Turn {
    /// 动画进度（0..1，缓出）。返回 None 表示已经结束。
    fn progress(&self, now: f64) -> Option<f32> {
        let t = ((now - self.start) / TURN_SECONDS) as f32;
        (t < 1.0).then(|| ease_out_cubic(t.max(0.0)))
    }

    /// 两页各自的纵向位移：旧页往翻页方向出去，新页从另一侧补齐。
    fn offsets(dir: f32, progress: f32, height: f32) -> (f32, f32) {
        (-dir * progress * height, dir * (1.0 - progress) * height)
    }
}

/// 三次缓出：起步快、收尾慢，翻页才有"甩一下停住"的手感。
fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// 一页要画的字。抽成数据是为了动画能连着画两页（排版结果不能同时借出来两次）。
struct PageDraw {
    /// 章首页的标题块：(章号, 章名)
    title: Option<(String, String)>,
    /// 每行的绘制数据
    lines: Vec<DrawLine>,
}

/// 一页里的一行。
struct DrawLine {
    /// 相对列顶的 y
    y: f32,
    text: String,
    size: f32,
    heading: bool,
}

/// 阅读屏的界面状态。正文由 `Reader` 提供，这里只管怎么画、怎么响应。
pub struct Reading {
    pub style: ReadingStyle,
    pub chrome: bool,
    /// 主题弹层开着没有
    pub swatches: bool,
    /// 字号弹层开着没有
    pub sizes: bool,
    /// 目录侧栏开着没有
    pub toc: bool,
    /// 目录侧栏的滚动偏移
    pub toc_scroll: f32,
    /// 正在翻页时非空
    turn: Option<Turn>,
    /// 调试用自翻页的计时点（`TXT_RS_AUTO_TURN`），release 里不读它
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    auto_next_at: f64,
}

impl Default for Reading {
    fn default() -> Self {
        Self {
            style: ReadingStyle::PAPER,
            chrome: true,
            swatches: false,
            sizes: false,
            toc: false,
            toc_scroll: 0.0,
            turn: None,
            auto_next_at: 0.0,
        }
    }
}

impl Reading {
    /// 画一屏并处理输入。返回动作由 `app` 执行（换屏/换主题）。
    pub fn show(&mut self, ui: &mut eframe::egui::Ui, reader: &mut Reader) -> Option<Action> {
        let rect = ui.max_rect();
        let painter = ui.painter().clone();

        painter.rect_filled(rect, 0, self.style.bg);
        self.paint_paper(&painter, rect);

        // 先排版再读输入：翻页要用到"这一章有几页"
        let column = self.column(rect);
        let line_height = reader.view(column.width(), column.height()).layout.line_height;

        let mut action = None;
        let mut turn_prev = false;
        let mut turn_next = false;

        ui.input(|input| {
            for event in &input.events {
                let Event::Key { key, pressed, .. } = event else {
                    continue;
                };
                if !*pressed {
                    continue;
                }

                match key {
                    Key::ArrowLeft | Key::A => turn_prev = true,
                    Key::ArrowRight | Key::D | Key::Space => turn_next = true,
                    Key::Escape => {
                        if self.toc {
                            self.toc = false;
                        } else {
                            action = Some(Action::Back);
                        }
                    }
                    _ => {}
                }
            }
        });

        // 控制条开着的时候先给控件让位，否则点"返回"会顺带翻一页
        if self.chrome
            && let Some(found) = self.chrome_clicks(ui, rect, &column, reader)
        {
            action = Some(found);
        }

        // 目录侧栏开着的时候，它独占点击：点行就跳章，点外面就关
        if self.toc {
            action = self.toc_clicks(ui, rect, reader).or(action);
            if action.is_some() {
                self.toc = false;
            }
            // 侧栏开着就别再让"点左三分之一"翻页
            turn_prev = false;
            turn_next = false;
        }

        // 开发期自翻页：只为了让动画能被逐帧截到，release 构建里没有这条路径
        if cfg!(debug_assertions)
            && let Some(interval) = std::env::var("TXT_RS_AUTO_TURN").ok().map(|value| {
                value.parse::<f64>().unwrap_or(1.2).max(0.2)
            })
        {
            let now = ui.input(|input| input.time);
            ui.ctx().request_repaint();
            if now >= self.auto_next_at {
                turn_next = true;
                self.auto_next_at = now + interval;
            }
        }

        if action.is_none()
            && let Some(pos) = ui.input(|input| input.pointer.interact_pos())
            && ui.input(|input| input.pointer.any_click())
            && rect.contains(pos)
        {
            match hit(rect, pos) {
                Hit::Prev => turn_prev = true,
                Hit::Next => turn_next = true,
                Hit::Chrome => {
                    self.chrome = !self.chrome;
                    // 收起控制条时顺手关掉挂在它上面的弹层，否则它们会留在屏幕上
                    if !self.chrome {
                        self.toc = false;
                        self.swatches = false;
                        self.sizes = false;
                    }
                }
            }
        }

        if turn_prev || turn_next {
            // 动画现场要在翻页前记下：翻完以后才知道有没有跨章
            let before_chapter = reader.chapter();
            let before_page = reader.page();

            if turn_prev {
                reader.prev(column.width(), column.height());
            }
            if turn_next {
                reader.next(column.width(), column.height());
            }

            self.start_turn(
                ui,
                reader,
                before_chapter,
                before_page,
                if turn_prev { -1.0 } else { 1.0 },
            );
        }

        self.paint_turn(&painter, column, reader, line_height);

        if self.chrome {
            self.paint_chrome(&painter, rect, reader, &column);
        }
        if self.toc {
            self.paint_toc(&painter, rect, reader);
        }

        action
    }

    /// 当前读到哪：章号 + 章内字节偏移。落盘和"换字号后回位"都用它。
    pub fn progress_point(&self, rect: Rect, reader: &mut Reader) -> (usize, u32) {
        let column = self.column(rect);
        let offset = reader
            .page_start_offset(column.width(), column.height())
            .unwrap_or(0);
        (reader.chapter(), offset)
    }

    /// 正文列：居中、限宽，上下留白。
    fn column(&self, rect: Rect) -> Rect {
        let width = (rect.width() - SIDE_MIN * 2.0).clamp(160.0, COLUMN_MAX);
        let height = (rect.height() - TOP_PAD - BOTTOM_PAD).max(120.0);

        // 目录侧栏开着时把正文整体右移，别被侧栏压住。只挪 x 不改宽度，
        // 页数因此不会变（重排的话翻页位置会跳）
        let left = if self.toc {
            let start = rect.left() + TOC_W + 12.0;
            let end = rect.right() - SIDE_MIN;
            let free = end - start;
            if free >= width {
                start + (free - width) / 2.0
            } else {
                rect.center().x - width / 2.0
            }
        } else {
            rect.center().x - width / 2.0
        };

        Rect::from_min_size(pos2(left, rect.top() + TOP_PAD), vec2(width, height))
    }

    /// 纸面：角部光晕 → 边缘压暗 → 横向纤维 → 细砂。都只压背景，不碰文字。
    fn paint_paper(&self, painter: &Painter, rect: Rect) {
        let dark = self.style.bg.r() < 128 && self.style.bg.g() < 128;
        let mark = self.style.mark;

        // 角部光晕：顶上稍亮一点，纸面不至于死平
        radial_rings(
            painter,
            Wash {
                center: pos2(rect.center().x, rect.top() - rect.height() * 0.10),
                rx: rect.width() * 0.45,
                ry: rect.height() * 0.30,
                from_t: 0.0,
                to_t: 0.7,
                inner: Color32::from_rgba_unmultiplied(mark.r(), mark.g(), mark.b(), 20),
                outer: Color32::TRANSPARENT,
            },
        );

        // 边缘压暗：中心透明，四周收到边上。椭圆半径要盖住四个角（0.7071 倍宽高），
        // 否则角上落在椭圆外、一点不压，反而能看到一圈弧形的接缝
        let (rgb, alpha) = if dark {
            ((0u8, 0u8, 0u8), 92u8)
        } else {
            ((110u8, 90u8, 60u8), 18u8)
        };
        radial_rings(
            painter,
            Wash {
                center: pos2(rect.center().x, rect.top() + rect.height() * 0.45),
                rx: rect.width() * std::f32::consts::FRAC_1_SQRT_2,
                ry: rect.height() * std::f32::consts::FRAC_1_SQRT_2,
                from_t: 0.55,
                to_t: 1.0,
                inner: Color32::TRANSPARENT,
                outer: Color32::from_rgba_unmultiplied(rgb.0, rgb.1, rgb.2, alpha),
            },
        );

        // 纤维：横向的纸浆纹（帘纹），一行行短横段，长短与浓淡由整数哈希定死
        let fiber = if dark {
            Color32::WHITE
        } else {
            Color32::BLACK
        };
        let mut y = rect.top();
        let mut row = 0u32;
        while y < rect.bottom() {
            let mut x = rect.left();
            let mut seg = 0u32;
            while x < rect.right() {
                if let Some(alpha) = fiber_at(row, seg, dark) {
                    let color = Color32::from_rgba_unmultiplied(fiber.r(), fiber.g(), fiber.b(), alpha);
                    painter.rect_filled(
                        Rect::from_min_size(pos2(x, y), vec2(FIBER_SEG - 3.0, 1.0)),
                        0,
                        color,
                    );
                }
                x += FIBER_SEG;
                seg += 1;
            }
            y += 2.0;
            row += 1;
        }

        // 细砂：2px 点、3px 步长，覆盖整面（整数哈希，静止不闪）
        let grain = if dark {
            Color32::from_white_alpha(6)
        } else {
            Color32::from_black_alpha(4)
        };
        let mut y = rect.top();
        let mut row = 0u32;
        while y < rect.bottom() {
            let mut x = rect.left();
            let mut col = 0u32;
            while x < rect.right() {
                if grain_at(col, row) {
                    painter.rect_filled(Rect::from_min_size(pos2(x, y), vec2(1.5, 1.5)), 0, grain);
                }
                x += 3.0;
                col += 1;
            }
            y += 3.0;
            row += 1;
        }
    }

    /// 翻页后决定放不放动画：同一章内才放，跨章直接切（旧页已经不在缓存里了）。
    fn start_turn(
        &mut self,
        ui: &eframe::egui::Ui,
        reader: &Reader,
        before_chapter: usize,
        before_page: usize,
        dir: f32,
    ) {
        let same_chapter = reader.chapter() == before_chapter;
        let moved = reader.page() != before_page;
        if !same_chapter || !moved {
            self.turn = None;
            return;
        }
        let now = ui.input(|input| input.time);
        self.turn = Some(Turn {
            chapter: before_chapter,
            from_page: before_page,
            dir,
            start: now,
        });
    }

    /// 有动画就画两页，没有就画一页。
    fn paint_turn(&mut self, painter: &Painter, column: Rect, reader: &mut Reader, line_height: f32) {
        let now = painter.ctx().input(|input| input.time);
        let running = self
            .turn
            .as_ref()
            .filter(|turn| turn.chapter == reader.chapter())
            .and_then(|turn| turn.progress(now).map(|p| (turn.from_page, turn.dir, p)));

        let Some((from_page, dir, progress)) = running else {
            self.turn = None;
            let draw = self.page_draw(reader, column, reader.page(), line_height);
            self.paint_draw(painter, column, &draw, 0.0, 1.0);
            return;
        };

        // 动画期间要持续重绘，否则只有指针动一下才走一帧
        painter.ctx().request_repaint();

        let (out_offset, in_offset) = Turn::offsets(dir, progress, column.height());

        let out = self.page_draw(reader, column, from_page, line_height);
        let into = self.page_draw(reader, column, reader.page(), line_height);

        self.paint_draw(painter, column, &out, out_offset, 1.0 - progress * 0.35);
        self.paint_draw(painter, column, &into, in_offset, 0.65 + progress * 0.35);
    }

    /// 把一页的字算成纯数据（相对列顶的 y），动画和静态都用它。
    fn page_draw(
        &self,
        reader: &mut Reader,
        column: Rect,
        page_index: usize,
        line_height: f32,
    ) -> PageDraw {
        let base = reader.font_size();
        let text = reader.chapter_text().to_owned();

        let mut draw = PageDraw {
            title: None,
            lines: Vec::new(),
        };

        // 章首标题的两段先取好，`view` 借用着 reader，取晚了借不出来
        let parts = reader.chapter_head_parts();
        let view = reader.view(column.width(), column.height());
        let Some(page) = view.layout.pages.get(page_index) else {
            return draw;
        };

        let mut y = 0.0;

        // 章首页：标题块单独画（居中、标签 + 大字），占掉排版里预留的额外高度
        if page_index == 0 && view.opener {
            draw.title = Some(parts);
            y += crate::reader::TITLE_EXTRA;
        }

        let first_body = if page_index == 0 && view.opener {
            page.lines.start + 1
        } else {
            page.lines.start
        };

        for line_index in first_body..page.lines.end {
            let Some(line) = view.layout.lines.get(line_index) else {
                break;
            };
            let raw = text
                .get(line.start() as usize..line.end() as usize)
                .unwrap_or("");
            let body = raw.trim_end_matches(['\r', '\n']).to_owned();
            let heading = view.is_heading(line_index);

            y += view.gap_before(line_index);

            if !body.is_empty() {
                let size = if heading { base + 6.0 } else { base };
                draw.lines.push(DrawLine {
                    y,
                    text: body,
                    size,
                    heading,
                });
            }

            y += line_height;
        }

        draw
    }

    /// 画一页数据。`offset` 是纵向位移，`alpha` 是整体不透明度（动画用）。
    fn paint_draw(&self, painter: &Painter, column: Rect, draw: &PageDraw, offset: f32, alpha: f32) {
        let panel = painter.with_clip_rect(column);
        let fade = |color: Color32| color.gamma_multiply(alpha);
        let top = column.top() + offset;

        if let Some((label, name)) = draw.title.as_ref() {
            if !label.is_empty() {
                // 章号按设计稿 `.32em` 拉开，egui 没有 tracking，只能逐字画
                tracked_center(
                    &panel,
                    pos2(column.center().x, top + 2.0),
                    label,
                    12.0,
                    0.32,
                    fade(self.style.fg2),
                );
            }
            tracked_center(
                &panel,
                pos2(column.center().x, top + 24.0),
                name,
                26.0,
                0.04,
                fade(self.style.fg),
            );
        }

        for line in &draw.lines {
            let y = top + line.y + if line.heading { 2.0 } else { 0.0 };
            let font = FontId::new(line.size, FontFamily::Proportional);
            let color = fade(self.style.fg);

            // 两端对齐：整行只差一点点时按块补空隙，填满列宽；差太多说明是段末短行，保持左对齐。
            // 宽度必须用 egui 自己量——排版用的是 cosmic 的字宽，和画出来的差一点点，
            // 拿排版算出来的宽度当基准会算出错的余量。
            let natural = panel
                .layout_no_wrap(line.text.clone(), font.clone(), color)
                .size()
                .x;
            let slack = column.width() - natural;

            if !line.heading && (0.5..=line.size * 1.2).contains(&slack) {
                draw_justified(&panel, pos2(column.left(), y), &line.text, font, slack, color);
            } else {
                panel.text(
                    pos2(column.left(), y),
                    Align2::LEFT_TOP,
                    &line.text,
                    font,
                    color,
                );
            }
        }
    }

    fn plate(&self, painter: &Painter, rect: Rect) {
        let dark = self.style.is_dark();
        let fill = if dark {
            Color32::from_white_alpha(40)
        } else {
            Color32::from_white_alpha(240)
        };
        let rim = if dark {
            Color32::from_white_alpha(56)
        } else {
            Color32::from_white_alpha(240)
        };
        let shadow = if dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 120)
        } else {
            Color32::from_rgba_unmultiplied(30, 34, 60, 34)
        };

        painter.add(
            Shadow {
                offset: [0, 10],
                blur: 22,
                spread: 0,
                color: shadow,
            }
            .as_shape(rect, BAR_RADIUS),
        );
        painter.rect_filled(rect, BAR_RADIUS, fill);
        painter.rect_stroke(
            rect,
            BAR_RADIUS,
            Stroke::new(1.0, rim),
            eframe::egui::StrokeKind::Inside,
        );
        glass::edge_band(painter, rect, BAR_RADIUS, 1.0, rim, true);
    }

    fn bar_top(&self, rect: Rect) -> Rect {
        Rect::from_min_size(
            pos2(rect.left() + BAR_MARGIN, rect.top() + BAR_TOP_Y),
            vec2(rect.width() - BAR_MARGIN * 2.0, BAR_TOP_H),
        )
    }

    fn bar_bottom(&self, rect: Rect) -> Rect {
        Rect::from_min_size(
            pos2(
                rect.left() + BAR_MARGIN,
                rect.bottom() - BAR_TOP_Y - BAR_BOTTOM_H,
            ),
            vec2(rect.width() - BAR_MARGIN * 2.0, BAR_BOTTOM_H),
        )
    }

    fn popover(&self, rect: Rect) -> Rect {
        let bar = self.bar_top(rect);
        Rect::from_min_size(
            pos2(bar.right() - 288.0, bar.bottom() + 10.0),
            vec2(288.0, 66.0),
        )
    }

    /// 字号弹层：挂在 `Aa` 胶囊下面，三个字号横排。
    fn size_popover(&self, rect: Rect) -> Rect {
        let bar = self.bar_top(rect);
        let chip = chip_rect(bar, 2);
        Rect::from_min_size(pos2(chip.left() - 56.0, bar.bottom() + 10.0), vec2(176.0, 54.0))
    }

    /// 字号弹层里第 `index` 个按钮。
    fn size_slot(&self, pop: Rect, index: usize) -> Rect {
        Rect::from_min_size(
            pos2(pop.left() + 10.0 + index as f32 * 54.0, pop.top() + 10.0),
            vec2(46.0, 34.0),
        )
    }

    /// 目录侧栏：压在正文上，顶在两条控制条之间。
    fn toc_panel(&self, rect: Rect) -> Rect {
        Rect::from_min_max(
            pos2(rect.left() + BAR_MARGIN, rect.top() + BAR_TOP_Y + BAR_TOP_H + 10.0),
            pos2(
                rect.left() + BAR_MARGIN + TOC_W,
                rect.bottom() - BAR_TOP_Y - BAR_BOTTOM_H - 10.0,
            ),
        )
    }

    /// 目录里能滚的那块（去掉表头）。
    fn toc_rows(&self, panel: Rect) -> Rect {
        Rect::from_min_max(
            pos2(panel.left(), panel.top() + TOC_HEAD_H),
            panel.max,
        )
    }

    /// 指针压在目录的第几行。落在滚出去的空白里返回 None。
    fn toc_row_at(&self, panel: Rect, pos: Pos2) -> Option<usize> {
        let rows = self.toc_rows(panel);
        if !rows.contains(pos) {
            return None;
        }
        let offset = pos.y - rows.top() + self.toc_scroll;
        let index = (offset / TOC_ROW_H).floor();
        (index >= 0.0).then_some(index as usize)
    }

    fn toc_max_scroll(&self, panel: Rect, count: usize) -> f32 {
        (count as f32 * TOC_ROW_H - self.toc_rows(panel).height()).max(0.0)
    }

    /// 目录侧栏的点击与滚轮。点行跳章，点外面关掉。
    fn toc_clicks(
        &mut self,
        ui: &eframe::egui::Ui,
        rect: Rect,
        reader: &Reader,
    ) -> Option<Action> {
        let panel = self.toc_panel(rect);
        let hover = ui.input(|input| input.pointer.hover_pos());

        if hover.is_some_and(|q| panel.contains(q)) {
            let wheel = ui.input(|input| input.smooth_scroll_delta.y);
            let max = self.toc_max_scroll(panel, reader.chapter_count());
            self.toc_scroll = (self.toc_scroll - wheel).clamp(0.0, max);
        }

        let pos = ui.input(|input| input.pointer.interact_pos())?;
        if !ui.input(|input| input.pointer.any_click()) {
            return None;
        }

        if let Some(index) = self.toc_row_at(panel, pos)
            && index < reader.chapter_count()
        {
            return Some(Action::Jump(index));
        }
        if !panel.contains(pos) {
            self.toc = false;
        }
        None
    }

    /// 画目录侧栏：表头 + 可见区间内的章名，当前章用 mark 色加左侧竖条。
    fn paint_toc(&self, painter: &Painter, rect: Rect, reader: &Reader) {
        let panel = self.toc_panel(rect);
        let rows = self.toc_rows(panel);
        let titles = reader.chapter_titles();
        let current = reader.chapter();
        let clip = painter.with_clip_rect(rect);

        self.plate(&clip, panel);

        clip.text(
            pos2(panel.left() + 18.0, panel.top() + 14.0),
            Align2::LEFT_TOP,
            "目录",
            FontId::new(15.0, FontFamily::Proportional),
            self.style.fg,
        );
        clip.text(
            pos2(panel.right() - 18.0, panel.top() + 16.0),
            Align2::RIGHT_TOP,
            format!("共 {} 章", titles.len()),
            FontId::new(11.0, FontFamily::Proportional),
            self.style.fg2,
        );

        let hover_row = painter
            .ctx()
            .pointer_hover_pos()
            .and_then(|pos| self.toc_row_at(panel, pos));

        let first = (self.toc_scroll / TOC_ROW_H).floor() as usize;
        let rows_h = rows.height();
        let visible = (rows_h / TOC_ROW_H).ceil() as usize + 1;
        let list = clip.with_clip_rect(rows);

        for (index, title) in titles
            .iter()
            .enumerate()
            .skip(first)
            .take(visible)
        {
            let top = rows.top() + index as f32 * TOC_ROW_H - self.toc_scroll;
            let row = Rect::from_min_size(
                pos2(rows.left() + 8.0, top + 3.0),
                vec2(rows.width() - 16.0, TOC_ROW_H - 6.0),
            );
            let active = index == current;

            if active {
                list.rect_filled(row, 10.0, Self::tint(self.style.mark, 0.12));
                list.rect_filled(
                    Rect::from_min_size(pos2(row.left(), row.top() + 8.0), vec2(3.0, row.height() - 16.0)),
                    2.0,
                    self.style.mark,
                );
            } else if hover_row == Some(index) {
                list.rect_filled(row, 10.0, Self::tint(self.style.fg, 0.05));
            }

            // 目录行只写章名：章表里的 title 本来就没有序号
            let text = if title.trim().is_empty() {
                format!("第 {} 章", index + 1)
            } else {
                title.clone()
            };

            list.text(
                pos2(row.left() + 12.0, row.center().y),
                Align2::LEFT_CENTER,
                format!("{:02}", index + 1),
                FontId::new(11.0, FontFamily::Proportional),
                self.style.fg2,
            );
            list.text(
                pos2(row.left() + 44.0, row.center().y),
                Align2::LEFT_CENTER,
                fit_label(&text, row.width() - 56.0, 13.0),
                FontId::new(13.0, FontFamily::Proportional),
                if active { self.style.fg } else { self.style.fg2 },
            );
        }

        // 滚动条：只在放不下时出现，给出"还有很多章"的暗示
        let max = self.toc_max_scroll(panel, titles.len());
        if max > 0.0 {
            let track = Rect::from_min_size(
                pos2(panel.right() - 6.0, rows.top()),
                vec2(2.0, rows.height()),
            );
            list.rect_filled(track, 1.0, Self::tint(self.style.fg, 0.08));
            let ratio = rows.height() / (titles.len() as f32 * TOC_ROW_H);
            let thumb_h = (track.height() * ratio).max(24.0);
            let thumb_y = track.top() + (track.height() - thumb_h) * (self.toc_scroll / max);
            list.rect_filled(
                Rect::from_min_size(pos2(track.left(), thumb_y), vec2(2.0, thumb_h)),
                1.0,
                Self::tint(self.style.mark, 0.55),
            );
        }
    }

    /// 控制条上的控件命中。返回要交给 app 的动作。
    fn chrome_clicks(
        &mut self,
        ui: &mut eframe::egui::Ui,
        rect: Rect,
        column: &Rect,
        reader: &mut Reader,
    ) -> Option<Action> {
        let pos = ui.input(|input| input.pointer.interact_pos())?;
        let clicked = ui.input(|input| input.pointer.any_click());
        let bar = self.bar_top(rect);

        let back = Rect::from_center_size(pos2(bar.left() + 26.0, bar.center().y), vec2(36.0, 36.0));
        let theme_chip = chip_rect(bar, 0);
        let toc_chip = chip_rect(bar, 1);
        let size_chip = chip_rect(bar, 2);

        if clicked && back.contains(pos) {
            return Some(Action::Back);
        }
        if clicked && theme_chip.contains(pos) {
            self.swatches = !self.swatches;
            self.sizes = false;
            return None;
        }
        if clicked && toc_chip.contains(pos) {
            self.toc = !self.toc;
            self.swatches = false;
            self.sizes = false;
            if self.toc {
                // 开的时候把当前章滚到能看见的位置，别让读者自己去找
                let panel = self.toc_panel(rect);
                let max = self.toc_max_scroll(panel, reader.chapter_count());
                self.toc_scroll = (reader.chapter() as f32 * TOC_ROW_H - TOC_ROW_H * 2.0)
                    .clamp(0.0, max);
            }
            return None;
        }
        if clicked && size_chip.contains(pos) {
            self.sizes = !self.sizes;
            self.swatches = false;
            self.toc = false;
            return None;
        }

        if self.sizes && clicked {
            let pop = self.size_popover(rect);
            for (index, size) in FONT_SIZES.iter().enumerate() {
                if self.size_slot(pop, index).contains(pos) {
                    self.sizes = false;
                    return Some(Action::Size(*size));
                }
            }
            if !pop.contains(pos) {
                self.sizes = false;
            }
        }

        if self.swatches && clicked {
            let pop = self.popover(rect);
            if pop.contains(pos) {
                let local = pos.x - pop.left() - 10.0;
                let index = (local / 70.0).floor();
                if (0.0..4.0).contains(&index) {
                    self.swatches = false;
                    return Some(Action::Style(index as usize));
                }
                return None;
            }
            self.swatches = false;
        }

        let _ = column;
        None
    }

    fn paint_chrome(&self, painter: &Painter, rect: Rect, reader: &mut Reader, column: &Rect) {
        let head = painter.with_clip_rect(rect);
        let pointer = painter.ctx().pointer_hover_pos();

        // ---- 顶栏：返回 / 书名 + 章名 / 主题 ----
        let bar = self.bar_top(rect);
        if pointer.is_some_and(|q| bar.contains(q)) {
            painter.ctx().set_cursor_icon(eframe::egui::CursorIcon::Default);
        }
        self.plate(&head, bar);

        let back = Rect::from_center_size(pos2(bar.left() + 26.0, bar.center().y), vec2(36.0, 36.0));
        let back_hover = pointer.is_some_and(|q| back.contains(q));
        if back_hover {
            head.rect_filled(back, 18.0, Self::tint(self.style.fg, 0.12));
            painter.ctx().set_cursor_icon(eframe::egui::CursorIcon::PointingHand);
        } else {
            head.rect_filled(back, 18.0, Self::tint(self.style.fg, 0.06));
        }
        head.text(
            back.center(),
            Align2::CENTER_CENTER,
            "‹",
            FontId::new(17.0, FontFamily::Proportional),
            self.style.fg,
        );

        let title_left = back.right() + 12.0;
        head.text(
            pos2(title_left, bar.center().y - 12.0),
            Align2::LEFT_TOP,
            reader.title(),
            FontId::new(13.0, FontFamily::Proportional),
            self.style.fg,
        );
        head.text(
            pos2(title_left, bar.center().y + 5.0),
            Align2::LEFT_TOP,
            reader.chapter_heading(),
            FontId::new(11.0, FontFamily::Proportional),
            self.style.fg2,
        );

        // 三个胶囊：Aa（最左）、目录、主题（最右）。开着的时候给一层底色，表示它是当前状态
        for (slot, label, open) in [
            (0, "主题", self.swatches),
            (1, "目录", self.toc),
            (2, "Aa", self.sizes),
        ] {
            let chip = chip_rect(bar, slot);
            let hovered = pointer.is_some_and(|q| chip.contains(q));
            if hovered {
                head.rect_filled(chip, 15.0, Self::tint(self.style.fg, 0.08));
                painter.ctx().set_cursor_icon(eframe::egui::CursorIcon::PointingHand);
            } else if open {
                head.rect_filled(chip, 15.0, Self::tint(self.style.mark, 0.10));
            }
            head.text(
                chip.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::new(12.0, FontFamily::Proportional),
                if open {
                    self.style.mark
                } else {
                    self.style.fg2
                },
            );
        }

        // ---- 主题弹层 ----
        if self.swatches {
            let pop = self.popover(rect);
            self.plate(&head, pop);
            for (index, style) in ReadingStyle::ALL.iter().enumerate() {
                let sw = Rect::from_min_size(
                    pos2(pop.left() + 10.0 + index as f32 * 70.0, pop.top() + 10.0),
                    vec2(62.0, 46.0),
                );
                head.rect_filled(sw, 10.0, style.bg);
                head.rect_stroke(
                    sw,
                    10.0,
                    Stroke::new(0.5, Self::tint(style.fg, 0.16)),
                    eframe::egui::StrokeKind::Inside,
                );
                if style.name == self.style.name {
                    head.rect_stroke(
                        sw,
                        10.0,
                        Stroke::new(2.0, style.mark),
                        eframe::egui::StrokeKind::Inside,
                    );
                }
                head.text(
                    sw.center(),
                    Align2::CENTER_CENTER,
                    style.name,
                    FontId::new(10.0, FontFamily::Proportional),
                    style.fg,
                );
            }
        }

        // ---- 字号弹层 ----
        if self.sizes {
            let pop = self.size_popover(rect);
            self.plate(&head, pop);
            let current = reader.font_size();
            for (index, size) in FONT_SIZES.iter().enumerate() {
                let slot = self.size_slot(pop, index);
                let active = (*size - current).abs() < 0.01;
                head.rect_filled(                    slot,
                    10.0,
                    if active {
                        Self::tint(self.style.mark, 0.14)
                    } else {
                        Self::tint(self.style.fg, 0.04)
                    },
                );
                if pointer.is_some_and(|q| slot.contains(q)) {
                    head.rect_filled(slot, 10.0, Self::tint(self.style.fg, 0.08));
                    painter.ctx().set_cursor_icon(eframe::egui::CursorIcon::PointingHand);
                }
                head.text(
                    slot.center(),
                    Align2::CENTER_CENTER,
                    "Aa",
                    // 三档实际只差 5 号字，按真实字号画几乎看不出区别；
                    // 预览按档位拉开，三颗 Aa 一眼能分出小、中、大
                    FontId::new(12.0 + index as f32 * 3.0, FontFamily::Proportional),
                    if active { self.style.mark } else { self.style.fg2 },
                );
            }
        }

        // ---- 底栏：全书 / 本章 + 进度线 ----
        let bar = self.bar_bottom(rect);
        self.plate(&head, bar);

        let whole = reader.book_progress(column.width(), column.height());
        let inside = reader.chapter_progress(column.width(), column.height());

        head.text(
            pos2(bar.left() + 20.0, bar.top() + 16.0),
            Align2::LEFT_TOP,
            format!("全书 {:.0}%", whole * 100.0),
            FontId::new(12.0, FontFamily::Proportional),
            self.style.fg2,
        );
        head.text(
            pos2(bar.right() - 20.0, bar.top() + 16.0),
            Align2::RIGHT_TOP,
            format!("本章 {:.0}%", inside * 100.0),
            FontId::new(12.0, FontFamily::Proportional),
            self.style.mark,
        );

        let track = Rect::from_min_size(
            pos2(bar.left() + 20.0, bar.bottom() - 22.0),
            vec2(bar.width() - 40.0, 3.0),
        );
        head.rect_filled(track, 2.0, self.style.line);
        let filled = Rect::from_min_max(
            track.min,
            pos2(track.left() + track.width() * whole, track.bottom()),
        );
        if filled.width() > 1.0 {
            // 进度条的光晕：底下垫一层更宽的半透明，做出 glow
            head.rect_filled(filled.expand2(vec2(0.0, 3.0)), 4.0, Self::tint(self.style.mark, 0.35));
            head.rect_filled(filled, 2.0, self.style.mark);
        }
    }

    fn tint(color: Color32, alpha: f32) -> Color32 {
        let a = (alpha * 255.0) as u8;
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
    }
}

/// 目录行放不下就截断加省略号。中文按 1 字宽算，西文按 0.55 字宽估。
fn fit_label(text: &str, width: f32, size: f32) -> String {
    let mut used = 0.0;
    let mut out = String::new();
    let mut cut = false;

    for ch in text.chars() {
        let w = if ch.is_ascii() { size * 0.55 } else { size };
        // 留一个省略号的位置
        if used + w > width - size {
            cut = true;
            break;
        }
        used += w;
        out.push(ch);
    }

    if cut {
        out.push('…');
    }
    out
}

/// 顶栏右侧的小胶囊。slot 0 是最右（主题），1 往左（目录）。
fn chip_rect(bar: Rect, slot: usize) -> Rect {
    Rect::from_center_size(
        pos2(bar.right() - 46.0 - slot as f32 * 64.0, bar.center().y),
        vec2(56.0, 30.0),
    )
}

/// 两端对齐时每块多少字。块越小越匀、排版次数越多；10 字一块，一行三五次排版。
const JUSTIFY_CHUNK: usize = 10;

/// 把一行拆成几块，块间均分剩余空隙。逐字补空隙要三十来次排版，
/// 按块只要三五次，中文正文看不出差别；西文尽量不切在单词中间。
fn split_chunks(text: &str, size: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut count = 0usize;
    let mut last_was_word = false;

    for ch in text.chars() {
        current.push(ch);
        count += 1;

        let word = ch.is_ascii_alphanumeric();
        let cut = count >= size && !(word && last_was_word) && !(word && count < size + 6);
        if cut {
            chunks.push(std::mem::take(&mut current));
            count = 0;
        }
        last_was_word = word;
    }

    if !current.is_empty() {
        chunks.push(current);
    }

    chunks
}

fn draw_justified(
    painter: &Painter,
    origin: Pos2,
    text: &str,
    font: FontId,
    slack: f32,
    color: Color32,
) {
    let chunks = split_chunks(text, JUSTIFY_CHUNK);
    if chunks.len() < 2 {
        painter.text(origin, Align2::LEFT_TOP, text, font, color);
        return;
    }

    let gap = slack / (chunks.len() - 1) as f32;
    let mut x = origin.x;

    for (index, chunk) in chunks.iter().enumerate() {
        painter.text(pos2(x, origin.y), Align2::LEFT_TOP, chunk, font.clone(), color);
        let width = painter
            .layout_no_wrap(chunk.clone(), font.clone(), color)
            .size()
            .x;
        x += width;
        if index + 1 < chunks.len() {
            x += gap;
        }
    }
}

/// 一圈径向渐变要铺成什么样。
struct Wash {
    center: Pos2,
    rx: f32,
    ry: f32,
    from_t: f32,
    to_t: f32,
    inner: Color32,
    outer: Color32,
}

/// 由内向外铺一圈圈的半透明色，做径向渐变（egui 没有渐变填充）。
fn radial_rings(painter: &Painter, wash: Wash) {
    const SEGS: usize = 48;
    // 环数越多越平滑：24 环在亮色主题下能看到一圈淡带（C-05）
    const RINGS: usize = 40;

    let Wash {
        center,
        rx,
        ry,
        from_t,
        to_t,
        inner,
        outer,
    } = wash;

    let mut mesh = Mesh::default();
    for ring in 0..RINGS {
        let t0 = from_t + (to_t - from_t) * (ring as f32 / RINGS as f32);
        let t1 = from_t + (to_t - from_t) * ((ring + 1) as f32 / RINGS as f32);
        let a0 = lerp_alpha(inner, outer, ring as f32 / RINGS as f32);
        let a1 = lerp_alpha(inner, outer, (ring + 1) as f32 / RINGS as f32);
        for seg in 0..SEGS {
            let ang0 = seg as f32 / SEGS as f32 * std::f32::consts::TAU;
            let ang1 = (seg + 1) as f32 / SEGS as f32 * std::f32::consts::TAU;
            let base = mesh.vertices.len() as u32;
            let inner0 = ellipse_at(center, rx, ry, t0, ang0);
            let inner1 = ellipse_at(center, rx, ry, t0, ang1);
            let outer0 = ellipse_at(center, rx, ry, t1, ang0);
            let outer1 = ellipse_at(center, rx, ry, t1, ang1);
            mesh.colored_vertex(inner0, a0);
            mesh.colored_vertex(inner1, a0);
            mesh.colored_vertex(outer1, a1);
            mesh.colored_vertex(outer0, a1);
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
    }

    painter.add(mesh);
}

/// 按 `em` 比例的字距逐字画一行居中文本。egui 的 `text` 不做 tracking，
/// 只有章号、章名这类短行值得拆开画，正文几千行不能这么干。
fn tracked_center(
    painter: &Painter,
    center_top: Pos2,
    text: &str,
    size: f32,
    tracking_em: f32,
    color: Color32,
) {
    let font = FontId::new(size, FontFamily::Proportional);
    let tracking = size * tracking_em;

    // 先量一遍，才知道整行从哪儿起笔。中文与西文可能落在不同字体上，
    // 行高会差一点点，按底边对齐，免得数字比汉字高半格。
    let galleys: Vec<_> = text
        .chars()
        .map(|ch| painter.layout_no_wrap(ch.to_string(), font.clone(), color))
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|galley| galley.size().x).collect();
    let tallest = galleys
        .iter()
        .map(|galley| galley.size().y)
        .fold(0.0_f32, f32::max);

    let total: f32 = widths.iter().sum::<f32>() + tracking * (widths.len() as f32 - 1.0).max(0.0);

    let mut x = center_top.x - total / 2.0;
    for ((ch, galley), width) in text.chars().zip(galleys).zip(widths.iter()) {
        let drop = tallest - galley.size().y;
        painter.text(
            pos2(x, center_top.y + drop),
            Align2::LEFT_TOP,
            ch,
            font.clone(),
            color,
        );
        x += width + tracking;
    }
}

fn ellipse_at(center: Pos2, rx: f32, ry: f32, t: f32, angle: f32) -> Pos2 {
    pos2(
        center.x + angle.cos() * rx * t,
        center.y + angle.sin() * ry * t,
    )
}

fn lerp_alpha(a: Color32, b: Color32, t: f32) -> Color32 {
    let k = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_unmultiplied(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()), k(a.a(), b.a()))
}

/// 细砂落点：二维整数哈希，约 12% 的点亮。
fn grain_at(x: u32, y: u32) -> bool {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h >> 16) & 0xFFFF) < 7_860
}

/// 纤维段宽。短段拼起来才像纸浆，长段会变成横线。
const FIBER_SEG: f32 = 56.0;

/// 某一段纤维画不画、多浓。约三成段落有，浓淡在 2~5 之间；
/// 暗色主题换成更亮的一点，免得在深底上完全看不见。
fn fiber_at(row: u32, seg: u32, dark: bool) -> Option<u8> {
    let mut h = row.wrapping_mul(2_654_435_761) ^ seg.wrapping_mul(40_503);
    h = (h ^ (h >> 15)).wrapping_mul(2_246_822_519);
    let pick = (h >> 12) & 0xFF;
    if pick >= 82 {
        return None;
    }

    let base = 2 + (h >> 24 & 0x3) as u8;
    // 深底上亮线更扎眼，只加一点点就够
    Some(if dark { base + 1 } else { base })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))
    }

    #[test]
    fn left_third_turns_prev() {
        assert_eq!(hit(rect(), pos2(10.0, 300.0)), Hit::Prev);
        assert_eq!(hit(rect(), pos2(299.0, 300.0)), Hit::Prev);
    }

    #[test]
    fn right_third_turns_next() {
        assert_eq!(hit(rect(), pos2(890.0, 300.0)), Hit::Next);
        assert_eq!(hit(rect(), pos2(601.0, 300.0)), Hit::Next);
    }

    #[test]
    fn middle_third_toggles_chrome() {
        assert_eq!(hit(rect(), pos2(450.0, 300.0)), Hit::Chrome);
    }

    #[test]
    fn chunks_split_evenly_and_keep_words_whole() {
        assert_eq!(
            split_chunks("一二三四五六七八九十十一", 10),
            vec!["一二三四五六七八九十".to_owned(), "十一".to_owned()]
        );
        assert_eq!(split_chunks("短行", 10).len(), 1, "放得下就别拆");

        // 西文单词不切开，最多多带几个字
        let latin = split_chunks("abcdefghijklmno pqrstu", 10);
        assert!(latin.iter().all(|chunk| chunk.chars().count() <= 10 + 6));
    }

    #[test]
    fn paper_noise_is_stable_and_soft() {
        // 同一格永远同一结果：纸纹不能每帧闪
        assert_eq!(grain_at(3, 7), grain_at(3, 7));
        assert_eq!(fiber_at(5, 9, false), fiber_at(5, 9, false));

        // 纤维只铺一部分段落，浓淡压在 2..=6，不能出现实线
        let cells: Vec<(u32, u32)> = (0..64)
            .flat_map(|row| (0..64).map(move |seg| (row, seg)))
            .collect();
        let light: Vec<u8> = cells
            .iter()
            .filter_map(|(row, seg)| fiber_at(*row, *seg, false))
            .collect();
        assert!(!light.is_empty(), "纤维总得有");
        assert!(light.len() < cells.len() / 2, "别铺满，留白才像纸");
        assert!(light.iter().all(|alpha| (2..=5).contains(alpha)));

        let dark: Vec<u8> = cells
            .iter()
            .filter_map(|(row, seg)| fiber_at(*row, *seg, true))
            .collect();
        assert!(dark.iter().all(|alpha| (3..=6).contains(alpha)));
    }

    #[test]
    fn easing_is_fast_first_and_lands_exactly() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        // 走了一半时间已经走完七成路，才像"甩一下停住"
        let half = ease_out_cubic(0.5);
        assert!(half > 0.7 && half < 0.9, "半场的进度是 {half}");
    }

    #[test]
    fn pages_slide_in_opposite_directions() {
        let height = 400.0;
        // 往后翻：旧页往上走，新页从下方补齐
        let (out, into) = Turn::offsets(1.0, 0.5, height);
        assert_eq!(out, -200.0);
        assert_eq!(into, 200.0);
        // 往前翻就是反过来
        let (out, into) = Turn::offsets(-1.0, 0.5, height);
        assert_eq!(out, 200.0);
        assert_eq!(into, -200.0);
    }

    #[test]
    fn turn_ends_after_the_duration() {
        let turn = Turn {
            chapter: 0,
            from_page: 0,
            dir: 1.0,
            start: 10.0,
        };
        assert_eq!(turn.progress(10.0), Some(0.0));
        assert!(turn.progress(10.0 + TURN_SECONDS * 0.5).is_some());
        assert_eq!(turn.progress(10.0 + TURN_SECONDS), None);
    }

    #[test]
    fn toc_rows_map_to_chapter_indexes() {
        let mut reading = Reading::default();
        let panel = reading.toc_panel(rect());
        let rows = reading.toc_rows(panel);

        reading.toc_scroll = 0.0;
        assert_eq!(reading.toc_row_at(panel, rows.min + vec2(4.0, 4.0)), Some(0));
        assert_eq!(
            reading.toc_row_at(panel, rows.min + vec2(4.0, TOC_ROW_H * 2.5)),
            Some(2)
        );

        // 滚了 46px，第一行被滚出去了：同样的落点应该指向第 2 行
        reading.toc_scroll = TOC_ROW_H;
        assert_eq!(
            reading.toc_row_at(panel, rows.min + vec2(4.0, 4.0)),
            Some(1)
        );

        // 表头与面板外都不算行
        assert_eq!(reading.toc_row_at(panel, panel.min + vec2(4.0, 4.0)), None);
        assert_eq!(reading.toc_row_at(panel, rect().min), None);
    }

    #[test]
    fn long_chapter_names_are_cut_with_an_ellipsis() {
        let long = "这一章的标题特别长，一定要被截断";
        let short = fit_label(long, 120.0, 13.0);
        assert!(short.ends_with('…'), "放不下时要加省略号，实际是 {short}");
        assert!(short.chars().count() < long.chars().count());

        assert_eq!(fit_label("短", 200.0, 13.0), "短", "放得下就原样");
    }

    #[test]
    fn chips_sit_inside_the_top_bar() {
        let bar = Rect::from_min_size(pos2(40.0, 18.0), vec2(1200.0, 54.0));
        let theme = chip_rect(bar, 0);
        let toc = chip_rect(bar, 1);
        assert!(bar.contains_rect(theme) && bar.contains_rect(toc));
        assert!(toc.right() < theme.left(), "目录在主题左边，不许压在一起");
    }
}