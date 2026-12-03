use std::path::PathBuf;

use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Vec2, emath::easing};

use crate::data::{self, Shelf};
use crate::glass;
use crate::reading::{Action, Reading};
use crate::reader::Reader;
use crate::shelf;
use crate::state;
use crate::theme::{self, Theme};

/// `Shift` 范围选的区间：起点缺省就只选当前一张，两端都夹进书库。
fn range_span(from: Option<usize>, index: usize, total: usize) -> Option<(usize, usize)> {
    if total == 0 {
        return None;
    }
    let index = index.min(total - 1);
    let from = from.unwrap_or(index).min(total - 1);
    Some((from.min(index), from.max(index)))
}

/// 卡片上按下鼠标后要做什么。遍历书库时只记意图，跳出循环再动手。
enum Pick {
    Open(usize),
    Toggle(usize),
    Range(usize),
    Delete(usize),
}

/// 提示条的存活时长，单位秒。
const TOAST_SECS: f64 = 4.0;

/// 一次后台导入的现场。线程只管导，计数与提示由主线程收尾。
struct ImportRun {
    rx: std::sync::mpsc::Receiver<data::ImportMsg>,
    done: usize,
    total: usize,
    imported: usize,
    duplicated: usize,
    failed: usize,
    /// 导入期间又拖进来的文件，等这一批跑完接着导
    queued: Vec<PathBuf>,
}

pub struct TxtApp {
    theme: Theme,
    ready: bool,
    shelf: Shelf,
    scroll: f32,
    /// 最后打开的那本（从阅读屏回来后还留着高亮）
    selected: Option<usize>,
    /// 多选中的书 id。存 id 不存序号：删一本以后序号全都会挪。
    picked: Vec<String>,
    /// `Shift` 范围选的起点（卡片序号）
    range_from: Option<usize>,
    /// 待确认删除的书 id，非空时弹确认面板
    confirm: Option<Vec<String>>,
    spec_at: Option<Pos2>,
    toast: Option<(String, f64)>,
    reading: Option<Reading>,
    reader: Option<Reader>,
    /// 正在读的书的 id，进度落盘要用
    open_id: Option<String>,
    settings: txt_store::Settings,
    progress: txt_store::Progress,
    /// 上次落盘的时刻，用来节流
    saved_at: f64,
    /// 后台导入，None 表示空闲
    import: Option<ImportRun>,
}

impl Default for TxtApp {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            ready: false,
            shelf: Shelf {
                books: Vec::new(),
                notice: None,
            },
            scroll: 0.0,
            selected: None,
            picked: Vec::new(),
            range_from: None,
            confirm: None,
            spec_at: None,
            toast: None,
            reading: None,
            reader: None,
            open_id: None,
            settings: txt_store::Settings::default(),
            progress: txt_store::Progress::empty(),
            saved_at: 0.0,
            import: None,
        }
    }
}

impl TxtApp {
    fn notify(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.toast = Some((text.into(), now));
    }

    /// 正文列的尺寸。阅读屏的 `Reading` 是从同一份窗口矩形算出来的，这里要跟它对齐，
    /// 否则"恢复上次读到哪里"会落到偏一页的位置。
    fn column_size(ctx: &egui::Context) -> (f32, f32) {
        let rect = ctx.content_rect();
        let width = (rect.width() - 80.0).clamp(160.0, 660.0);
        let height = (rect.height() - 192.0).max(120.0);
        (width, height)
    }

    /// 按设置建度量器。字号变了就得换一个，`CosmicMeasure` 的行高是建的时候定的。
    fn measure_for(font_size: f32) -> Box<dyn txt_layout::measure::Measure> {
        let style = txt_layout::TextStyle {
            family: None,
            font_size,
            line_height: font_size * 2.0,
        };
        Box::new(txt_layout::CosmicMeasure::new(style))
    }

    /// 记下当前读到哪里，顺手把"上次打开的书"写上。
    fn record_progress(&mut self, ctx: &egui::Context) {
        let (Some(reading), Some(reader)) = (self.reading.as_ref(), self.reader.as_mut()) else {
            return;
        };
        let Some(id) = self.open_id.clone() else {
            return;
        };

        let now = ctx.input(|input| input.time);
        let (width, height) = Self::column_size(ctx);
        let (chapter, offset) = reading.progress_point(ctx.content_rect(), reader);
        let percent = reader.book_progress(width, height);

        self.progress
            .record(&id, chapter, offset, percent, state::now_secs());
        self.settings.last_book = Some(id);
        state::save_progress(&self.progress);
        state::save_settings(&self.settings);
        self.saved_at = now;
    }

    /// 进阅读：读正文、建度量器、按上次进度回位。失败只提示，不进阅读屏。
    fn open_book(&mut self, ctx: &egui::Context, index: usize) {
        let Some(book) = self.shelf.books.get(index).cloned() else {
            return;
        };

        let text = match data::open_book(&book) {
            Ok(text) => text,
            Err(error) => {
                self.notify(ctx, error);
                return;
            }
        };

        let font_size = self.settings.font_size;
        let mut reader = Reader::new(
            book.title.clone(),
            text,
            Self::measure_for(font_size),
            font_size,
        );

        if let Some(pos) = self.progress.get(&book.id).cloned() {
            let (width, height) = Self::column_size(ctx);
            reader.seek(pos.chapter as usize, pos.offset, width, height);
        }

        let mut reading = Reading::default();
        reading.style = crate::theme::ReadingStyle::ALL
            .get(self.settings.theme)
            .copied()
            .unwrap_or(crate::theme::ReadingStyle::PAPER);

        self.reader = Some(reader);
        self.reading = Some(reading);
        self.open_id = Some(book.id.clone());
        self.settings.last_book = Some(book.id);
        state::save_settings(&self.settings);
        self.selected = Some(index);
    }

    /// 放进后台导入。已经在导的时候不另起线程，排到下一批。
    fn start_import(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }

        if let Some(run) = self.import.as_mut() {
            run.queued.extend(paths);
            self.notify(ctx, "正在导入，这些文件排到下一批");
            return;
        }

        let total = paths.len();
        match data::start_import(paths) {
            Some(rx) => {
                self.import = Some(ImportRun {
                    rx,
                    done: 0,
                    total,
                    imported: 0,
                    duplicated: 0,
                    failed: 0,
                    queued: Vec::new(),
                });
            }
            None => self.notify(ctx, "当前平台不支持导入"),
        }
    }

    /// 收后台线程的消息。这一批跑完才重新读盘，别每导入一本就读一遍清单。
    fn poll_import(&mut self, ctx: &egui::Context) {
        let mut first_error: Option<String> = None;
        let mut finished = false;
        let mut counts: Option<(usize, usize, usize)> = None;
        // 每导进一本就让书库刷新一次，标题栏的"N 本"跟着长，不至于一直显示 0 本
        let mut grew = false;

        if let Some(run) = self.import.as_mut() {
            while let Ok(message) = run.rx.try_recv() {
                match message {
                    data::ImportMsg::Done { .. } => {
                        run.done += 1;
                        run.imported += 1;
                        grew = true;
                    }
                    data::ImportMsg::Duplicate { .. } => {
                        run.done += 1;
                        run.duplicated += 1;
                    }
                    data::ImportMsg::Failed { name, error } => {
                        run.done += 1;
                        run.failed += 1;
                        if first_error.is_none() {
                            first_error = Some(format!("《{name}》导入失败：{error}"));
                        }
                    }
                    data::ImportMsg::Finished { .. } => finished = true,
                }
            }
            if finished {
                counts = Some((run.imported, run.duplicated, run.failed));
            }
        }

        // 有失败就让第一条错误顶上去，否则只报汇总
        let had_error = first_error.is_some();
        if let Some(error) = first_error {
            self.notify(ctx, error);
        }
        if grew && !finished {
            self.shelf = Shelf::load();
        }

        if !finished {
            // 线程还在跑：让界面继续动，进度线才走
            if self.import.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
            return;
        }

        let Some(run) = self.import.take() else {
            return;
        };
        self.shelf = Shelf::load();

        if !had_error
            && let Some((imported, duplicated, failed)) = counts
        {
            self.notify(ctx, shelf::format_import_summary(imported, duplicated, failed));
        }

        if !run.queued.is_empty() {
            self.start_import(ctx, run.queued);
        }
    }

    fn import_picked(&mut self, ctx: &egui::Context) {
        let picked = data::pick_txt_files();
        self.start_import(ctx, picked);
    }

    /// 真删。删完重新读盘，选中与游标一起清掉——索引已经对不上了。
    fn delete_ids(&mut self, ctx: &egui::Context, ids: &[String]) {
        self.confirm = None;
        match self.shelf.delete_books(ids) {
            Ok(0) => self.notify(ctx, "没有可删的书"),
            Ok(count) => {
                self.notify(ctx, format!("已删除 {count} 本"));
                self.picked.clear();
                self.range_from = None;
                self.selected = None;
                // 删掉的书不留进度，否则同名新书可能读到旧位置
                for id in ids {
                    self.progress.forget(id);
                }
                state::save_progress(&self.progress);
            }
            Err(error) => self.notify(ctx, format!("删除失败：{error}")),
        }
    }
}

impl eframe::App for TxtApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if !self.ready {
            theme::install_cjk_font(&ctx);
            self.theme.apply(&ctx);
            self.shelf = Shelf::load();
            self.settings = state::load_settings().sanitized(crate::theme::ReadingStyle::ALL.len());
            self.progress = state::load_progress();
            self.ready = true;

            // 开发期按环境变量批量导入，给"导入进行中"的界面造现场
            if cfg!(debug_assertions)
                && let Ok(list) = std::env::var("TXT_RS_IMPORT")
            {
                let paths: Vec<PathBuf> = list
                    .split(';')
                    .filter(|entry| !entry.is_empty())
                    .map(PathBuf::from)
                    .collect();
                self.start_import(&ctx, paths);
            }

            // 开发期直开第一本，好截图核对版式；release 构建里不存在这条路径
            if cfg!(debug_assertions)
                && std::env::var_os("TXT_RS_OPEN_FIRST").is_some()
                && !self.shelf.books.is_empty()
            {
                self.open_book(&ctx, 0);

                // 再往后翻几页，给"缩放回位"准备一个非首页的现场
                let skip = std::env::var("TXT_RS_SKIP_PAGES")
                    .ok()
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(0);
                if let Some(reader) = self.reader.as_mut() {
                    let (width, height) = Self::column_size(&ctx);
                    for _ in 0..skip {
                        reader.next(width, height);
                    }
                }

                // 目录侧栏、字号弹层也留直开钩子，省得为了截图去点鼠标
                if std::env::var_os("TXT_RS_TOC").is_some()
                    && let Some(reading) = self.reading.as_mut()
                {
                    reading.toc = true;
                    if let Some(reader) = self.reader.as_ref() {
                        reading.toc_scroll = (reader.chapter() as f32 * 46.0).max(0.0);
                    }
                }
                if std::env::var_os("TXT_RS_SIZES").is_some()
                    && let Some(reading) = self.reading.as_mut()
                {
                    reading.sizes = true;
                }
            }

            // 开发期给"选中态/删除确认"造现场，同样只在 debug 构建里存在
            if cfg!(debug_assertions)
                && let Some(first) = self.shelf.books.first().map(|book| book.id.clone())
            {
                if std::env::var_os("TXT_RS_PICK_FIRST").is_some() {
                    self.picked = vec![first.clone()];
                    self.range_from = Some(0);
                }
                if std::env::var_os("TXT_RS_CONFIRM_FIRST").is_some() {
                    self.confirm = Some(vec![first]);
                }
            }
        }

        // 阅读屏是静态画面，不需要持续重绘
        if self.reader.is_none() {
            ctx.request_repaint();
        }

        // 阅读屏在借用里跑，动作先收下来，出来再改自己
        let mut new_theme = None;
        let action = {
            let mut action = None;
            if let (Some(reading), Some(reader)) = (self.reading.as_mut(), self.reader.as_mut()) {
                action = reading.show(ui, reader);
                if let Some(Action::Style(index)) = action {
                    if let Some(style) = crate::theme::ReadingStyle::ALL.get(index) {
                        reading.style = *style;
                    }
                    new_theme = Some(index);
                }
            }
            action
        };

        if self.reading.is_some() {
            // 进度每两秒最多落一次盘；退出、跳章、换字号都单独补一次
            let now = ctx.input(|input| input.time);
            if now - self.saved_at > 2.0 {
                self.record_progress(&ctx);
            }

            match action {
                Some(Action::Back) => {
                    self.record_progress(&ctx);
                    self.reading = None;
                    self.reader = None;
                    self.open_id = None;
                }
                Some(Action::Jump(index)) => {
                    if let Some(reader) = self.reader.as_mut() {
                        reader.jump(index);
                    }
                    self.record_progress(&ctx);
                }
                Some(Action::Size(size)) => {
                    // 换字号会重排：先记锚点，换完再回位，否则读者会被弹回章首
                    let (width, height) = Self::column_size(&ctx);
                    if let Some(reader) = self.reader.as_mut() {
                        let offset = reader.page_start_offset(width, height).unwrap_or(0);
                        let chapter = reader.chapter();
                        reader.set_font_size(size, Self::measure_for(size));
                        reader.seek(chapter, offset, width, height);
                    }
                    self.settings.font_size = size;
                    state::save_settings(&self.settings);
                }
                _ => {}
            }

            if let Some(index) = new_theme {
                self.settings.theme = index;
                state::save_settings(&self.settings);
            }
            return;
        }


        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.start_import(&ctx, dropped);
        }

        // 后台导入的消息每帧收一次
        self.poll_import(&ctx);

        // Delete 起确认、Esc 退确认或清空选择（确认面板优先吃掉按键）
        let (want_delete, want_escape) =
            ctx.input(|i| (i.key_pressed(egui::Key::Delete), i.key_pressed(egui::Key::Escape)));
        if want_escape {
            if self.confirm.is_some() {
                self.confirm = None;
            } else {
                self.picked.clear();
                self.range_from = None;
            }
        }
        if want_delete && !self.picked.is_empty() && self.confirm.is_none() {
            self.confirm = Some(self.picked.clone());
        }

        let rect = ui.max_rect();
        let time = ctx.input(|i| i.time) as f32;
        let pointer = ctx.pointer_hover_pos();
        let painter = ui.painter().clone();

        glass::aurora(&painter, rect, time);
        glass::dust(&painter, rect, time, 56);

        let pad = shelf::PAD;
        let books_len = self.shelf.books.len();
        let total_bytes = self.shelf.total_bytes();

        painter.text(
            Pos2::new(rect.left() + pad, rect.top() + 26.0),
            Align2::LEFT_TOP,
            "书库",
            FontId::proportional(self.theme.h1),
            self.theme.ink,
        );
        painter.text(
            Pos2::new(rect.left() + pad, rect.top() + 68.0),
            Align2::LEFT_TOP,
            format!("{books_len} 本 · 共 {}", shelf::format_bytes(total_bytes)),
            FontId::proportional(self.theme.body),
            self.theme.ink2,
        );

        let cta = Rect::from_min_size(
            Pos2::new(rect.right() - pad - 116.0, rect.top() + 26.0),
            Vec2::new(116.0, 38.0),
        );
        let cta_hovered = pointer.is_some_and(|q| cta.contains(q));
        let cta_t = ctx.animate_bool_with_time_and_easing(
            ui.scope_id().with("cta"),
            cta_hovered,
            glass::HOVER_TIME,
            easing::cubic_out,
        );
        if cta_hovered {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        glass::button(
            &painter,
            cta,
            self.theme.radius_ctl,
            self.theme.accent_deep,
            cta_t,
        );
        painter.text(
            cta.center(),
            Align2::CENTER_CENTER,
            "导入 TXT",
            FontId::proportional(self.theme.body),
            Color32::WHITE,
        );
        if cta_hovered && ctx.input(|i| i.pointer.primary_clicked()) {
            self.import_picked(&ctx);
        }

        let content = Rect::from_min_max(
            Pos2::new(rect.left() + pad, rect.top() + 112.0),
            Pos2::new(rect.right() - pad, rect.bottom() - 52.0),
        );

        // 第一批还在导的时候别喊"书库还是空的"，那句话会跟底部进度板打架
        if books_len == 0 && self.import.is_none() {
            let button = shelf::draw_empty(&painter, &self.theme, content);
            let button_hovered = pointer.is_some_and(|q| button.contains(q));
            if button_hovered {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
                if ctx.input(|i| i.pointer.primary_clicked()) {
                    self.import_picked(&ctx);
                }
            }
        } else {
            let grid = shelf::grid_of(content, books_len);
            let max_scroll = (grid.height - content.height()).max(0.0);

            if pointer.is_some_and(|q| content.contains(q)) {
                let wheel = ctx.input(|i| i.smooth_scroll_delta.y);
                self.scroll -= wheel;
            }
            self.scroll = self.scroll.clamp(0.0, max_scroll);

            let clipped = painter.with_clip_rect(content);
            let mut hovered_card = false;
            let mut pick: Option<Pick> = None;
            // 一帧只取一次时钟，几十张卡各取一次没有意义
            let stamp = state::now_secs();

            let clicked = !self.confirm.is_some() && ctx.input(|i| i.pointer.primary_clicked());
            let mods = ctx.input(|i| i.modifiers);

            for (index, book) in self.shelf.books.iter().enumerate() {
                let card = grid
                    .rect_of(content, index)
                    .translate(Vec2::new(0.0, -self.scroll));
                if !content.intersects(card) {
                    continue;
                }

                let hovered = pointer.is_some_and(|q| content.contains(q) && card.contains(q));
                let t = ctx.animate_bool_with_time_and_easing(
                    ui.scope_id().with(("book", index)),
                    hovered,
                    glass::HOVER_TIME,
                    easing::cubic_out,
                );
                let grow = 1.0 + 0.012 * t;
                let lifted = Rect::from_center_size(card.center(), card.size() * grow)
                    .translate(Vec2::new(0.0, -4.0 * t));

                let tint = shelf::palette_of(&book.id);
                let meta = shelf::format_meta(book.chapters, book.bytes);
                let age = self
                    .progress
                    .get(&book.id)
                    .and_then(|pos| shelf::format_age(pos.updated_at, stamp));
                let percent = self
                    .progress
                    .get(&book.id)
                    .map(|pos| pos.percent)
                    .filter(|percent| *percent > 0.0);
                let note = shelf::format_note(percent, age.as_deref());
                let note = note.as_deref();
                let marked = self.picked.iter().any(|id| id == &book.id);
                let delete_hot = pointer
                    .is_some_and(|q| content.contains(q) && shelf::delete_rect(lifted).contains(q));

                shelf::draw_card(
                    &clipped,
                    &self.theme,
                    lifted,
                    &shelf::CardView {
                        title: &book.title,
                        meta: &meta,
                        note,
                        percent,
                        tint,
                        hover: t,
                        selected: marked,
                        deletable: hovered || marked,
                        delete_hot,
                    },
                );

                if hovered {
                    hovered_card = true;
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                    self.spec_at = pointer;
                    if let Some(q) = self.spec_at {
                        glass::specular(
                            &clipped.with_clip_rect(lifted),
                            q,
                            140.0,
                            Color32::from_white_alpha((96.0 * t) as u8),
                        );
                    }
                    if clicked {
                        pick = Some(if delete_hot {
                            Pick::Delete(index)
                        } else if mods.shift {
                            Pick::Range(index)
                        } else if mods.ctrl || mods.command {
                            Pick::Toggle(index)
                        } else {
                            Pick::Open(index)
                        });
                    }
                }
            }

            // 点开一本书：先跳出遍历再换屏，别在借用 books 时改自己
            match pick {
                Some(Pick::Open(index)) => {
                    self.picked.clear();
                    self.range_from = None;
                    self.open_book(&ctx, index);
                    return;
                }
                Some(Pick::Toggle(index)) => {
                    if let Some(id) = self.shelf.books.get(index).map(|book| book.id.clone()) {
                        if let Some(at) = self.picked.iter().position(|pick| *pick == id) {
                            self.picked.remove(at);
                        } else {
                            self.picked.push(id);
                        }
                    }
                    self.range_from = Some(index);
                }
                Some(Pick::Range(index)) => {
                    if let Some((from, to)) = range_span(self.range_from, index, self.shelf.books.len())
                    {
                        self.picked = self.shelf.books[from..=to]
                            .iter()
                            .map(|book| book.id.clone())
                            .collect();
                    }
                }
                Some(Pick::Delete(index)) => {
                    if let Some(id) = self.shelf.books.get(index).map(|book| book.id.clone()) {
                        self.confirm = Some(vec![id]);
                    }
                }
                None => {}
            }

            if !hovered_card {
                self.spec_at = None;
            }

            if max_scroll > 0.0 {
                let track = Rect::from_min_size(
                    Pos2::new(content.right() + 8.0, content.top()),
                    Vec2::new(3.0, content.height()),
                );
                let ratio = content.height() / grid.height;
                let thumb_h = (track.height() * ratio).max(28.0);
                let thumb_y = track.top()
                    + (track.height() - thumb_h) * (self.scroll / max_scroll).clamp(0.0, 1.0);
                painter.rect_filled(track, 2, Color32::from_white_alpha(70));
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(track.left(), thumb_y), Vec2::new(3.0, thumb_h)),
                    2,
                    Color32::from_white_alpha(150),
                );
            }
        }

        // 删除确认：盖在书库上，两个按钮都要点名才动手
        if let Some(ids) = self.confirm.clone() {
            let buttons = shelf::draw_confirm(&painter, &self.theme, rect, ids.len());
            let over = pointer.filter(|q| buttons.panel.contains(*q));
            if over.is_some_and(|q| buttons.cancel.contains(q) || buttons.confirm.contains(q)) {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            if ctx.input(|i| i.pointer.primary_clicked())
                && let Some(q) = pointer
            {
                if buttons.confirm.contains(q) {
                    self.delete_ids(&ctx, &ids);
                } else if buttons.cancel.contains(q) || !buttons.panel.contains(q) {
                    self.confirm = None;
                }
            }
        }

        let notice = self.shelf.notice.clone();
        let toast = match (&self.toast, notice) {
            (Some((text, at)), _) if (time as f64) - *at < TOAST_SECS => Some(text.clone()),
            (_, Some(text)) => Some(text),
            _ => None,
        };
        if let Some(run) = self.import.as_ref() {
            shelf::draw_import(&painter, &self.theme, rect, run.done, run.total, time);
        }

        if let Some(text) = toast {
            shelf::draw_toast(&painter, &self.theme, rect, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_range_runs_both_ways() {
        assert_eq!(range_span(Some(1), 4, 6), Some((1, 4)));
        assert_eq!(range_span(Some(4), 1, 6), Some((1, 4)));
        assert_eq!(range_span(Some(3), 3, 6), Some((3, 3)));
    }

    #[test]
    fn shift_range_without_anchor_is_a_single_card() {
        assert_eq!(range_span(None, 2, 6), Some((2, 2)));
    }

    #[test]
    fn shift_range_is_clamped_to_the_shelf() {
        assert_eq!(range_span(Some(4), 9, 5), Some((4, 4)), "越界下标要夹到最后一本");
        assert_eq!(range_span(Some(9), 2, 5), Some((2, 4)));
        assert_eq!(range_span(Some(0), 0, 0), None, "空书库没有可选的区间");
    }
}
