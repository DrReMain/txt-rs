// wasm 下入口是 wasm_bindgen(start)，不是 fn main
#![cfg_attr(target_family = "wasm", no_main)]

mod assets;
mod chrome;
mod feature;
mod route;
mod theme;
mod ui;

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Context, DismissEvent, Entity, FocusHandle, Focusable, KeyDownEvent, Subscription, Window,
    div, prelude::*,
};
use gpui_platform::application;
use txt_core::{BookId, Cross, LibraryStore, mock::MockLibrary};

use assets::{Assets, FONT_FAMILY};
use feature::directory::{DirectoryEvent, DirectoryView};
use feature::font_size_picker::{FontSizeEvent, FontSizePicker};
use feature::paper_picker::{PaperEvent, PaperPicker};
use feature::reader_bar::{ReaderBar, ReaderBarEvent};
use feature::reading::{FONT_SIZE_DEFAULT, OpenAt, Opening, Paragraph, ReadingEvent, ReadingView};
use feature::shelf::{ShelfEvent, ShelfView};
use route::Route;
use theme::paper::{self, PaperKind};
use ui::overlay::{OverlaySlot, OverlayView};

pub struct Root {
    route: Route,
    history: Vec<Route>,
    // 数据源是唯一入口：换 mock 换真实解析器都不动视图
    store: Arc<dyn LibraryStore>,
    shelf: Entity<ShelfView>,
    reading: Entity<ReadingView>,
    // 纸张只作用于阅读页，但归 Root 记住：翻章、回书库再进来都该是同一张纸
    paper: PaperKind,
    // 字号同理：归 Root 记住，阅读页只是执行者
    font_size: f32,
    // 键盘翻页要有人接键：Root 自己是焦点持有者，子浮层拿焦点时事件仍会冒泡上来
    focus: FocusHandle,
    directory: OverlaySlot<DirectoryView>,
    paper_picker: OverlaySlot<PaperPicker>,
    font_picker: OverlaySlot<FontSizePicker>,
    reader_bar: OverlaySlot<ReaderBar>,
    rev: u64,
    seen_rev: u64,
    _subscriptions: Vec<Subscription>,
}

impl Root {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store: Arc<dyn LibraryStore> = Arc::new(MockLibrary::new());

        let shelf_store = store.clone();
        let shelf = cx.new(|cx| ShelfView::new(shelf_store.as_ref(), cx));
        let reading = cx.new(ReadingView::new);
        // 窗口缩放不触发 render，只能靠 bounds 观察者把排版作废
        reading.update(cx, |view, cx| view.watch_resize(window, cx));

        // 订阅要持有，否则 new 结束就静默失效。用 subscribe_in 是为了回调里能拿到 window
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &shelf,
            window,
            |this, _view, event: &ShelfEvent, window, cx| {
                let ShelfEvent::Open(book) = event;
                this.navigate(
                    Route::Reading {
                        book: book.clone(),
                        chapter: 1,
                    },
                    cx,
                );
                // 进阅读页把焦点收到 Root：方向键、A/D 才能收到。
                // 子浮层（胶囊/目录）自己拿焦点时，事件仍会冒泡到 Root
                window.focus(&this.focus, cx);
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &reading,
            window,
            |this, _view, event: &ReadingEvent, window, cx| match event {
                ReadingEvent::CenterZone => this.toggle_reader_bar(window, cx),
                ReadingEvent::LeftZone => this.turn_reading_page(false, window, cx),
                ReadingEvent::RightZone => this.turn_reading_page(true, window, cx),
            },
        ));

        Self {
            route: Route::Shelf,
            history: vec![Route::Shelf],
            store,
            shelf,
            reading,
            paper: paper::default_kind(),
            font_size: FONT_SIZE_DEFAULT,
            focus: cx.focus_handle(),
            directory: OverlaySlot::default(),
            paper_picker: OverlaySlot::default(),
            font_picker: OverlaySlot::default(),
            reader_bar: OverlaySlot::default(),
            rev: 0,
            seen_rev: 0,
            _subscriptions: subscriptions,
        }
    }

    // 所有"改了状态要重绘"的唯一入口：先改、再升版本、再通知
    fn mutate(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self)) {
        f(self);
        self.rev += 1;
        cx.notify();
    }

    fn can_go_back(&self) -> bool {
        self.history.len() > 1
    }

    // 把路由参数喂给子 view。反过来的顺序会有一帧"路由已是阅读页、子 view 还没有书"
    fn apply_route_params(&mut self, route: &Route, cx: &mut Context<Self>) {
        self.apply_route_params_at(route, OpenAt::Top, cx);
    }

    fn apply_route_params_at(&mut self, route: &Route, at: OpenAt, cx: &mut Context<Self>) {
        if let Route::Reading { book, chapter } = route {
            let (book, number, paper) = (book.clone(), *chapter, self.paper);
            let font_size = self.font_size;

            // 正文在这里向数据源要：view 只画别人给它的东西
            let Some(entry) = self.store.chapter(book.clone(), number) else {
                eprintln!("[root] 取不到第 {number} 章");
                return;
            };
            let Some(text) = self.store.text(book.clone()) else {
                return;
            };

            let body = &text[entry.body.start as usize..entry.body.end as usize];
            // 每段带上"章内起始字节"：窗口是字节窗口，进度也按字节算
            let mut paras = Vec::new();
            let mut at_byte = 0u32;
            for line in body.split('\n') {
                let line_start = at_byte;
                at_byte += line.len() as u32 + 1;
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let lead = line.len() - line.trim_start().len();
                paras.push(Paragraph {
                    start: line_start + lead as u32,
                    text: trimmed.to_owned(),
                });
            }
            // 总章数给阅读页算"整本读到哪了"，UI 不自己数
            let total = self.store.toc(book.clone()).map_or(0, |toc| toc.len()) as u32;

            let before = entry.body.start;
            let book_bytes = text.len() as u32;

            self.reading.update(cx, |view, cx| {
                view.open(
                    Opening {
                        book,
                        chapter: entry,
                        total,
                        paras,
                        before,
                        book_bytes,
                        at,
                    },
                    cx,
                );
                view.set_paper(paper, cx);
                view.set_font_size(font_size, cx);
            });
        }
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route == route {
            return;
        }

        // 换页时浮层不该跟着漂过去
        self.dismiss_overlays_now(cx);

        let params = route.clone();
        self.mutate(cx, move |root| {
            root.history.push(route.clone());
            root.route = route;
        });
        self.apply_route_params(&params, cx);
    }

    // 就地替换栈顶。跳章不是"又开了一页"，返回仍应回到书库而不是上一章
    fn replace(&mut self, route: Route, cx: &mut Context<Self>) {
        self.replace_at(route, OpenAt::Top, cx);
    }

    fn replace_at(&mut self, route: Route, at: OpenAt, cx: &mut Context<Self>) {
        if self.route == route && at == OpenAt::Top {
            return;
        }

        let params = route.clone();
        self.mutate(cx, move |root| {
            if let Some(top) = root.history.last_mut() {
                *top = route.clone();
            }
            root.route = route;
        });
        self.apply_route_params_at(&params, at, cx);
    }

    fn chapter_total(&self, book: &BookId) -> u32 {
        self.store.toc(book.clone()).map_or(0, |toc| toc.len()) as u32
    }

    // 翻页的唯一入口：章内翻页交给 ReadingView，翻出章外由这里换章
    fn turn_reading_page(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let cross = self
            .reading
            .update(cx, |view, cx| view.turn_page(forward, window, cx));

        let Route::Reading { book, chapter } = &self.route else {
            return;
        };
        let (book, chapter) = (book.clone(), *chapter);
        let total = self.chapter_total(&book);

        match cross {
            // 往后翻到章末：进下一章的第一屏
            Cross::NextChapter if chapter < total => {
                self.replace(
                    Route::Reading {
                        book,
                        chapter: chapter + 1,
                    },
                    cx,
                );
            }
            // 往前翻到章首：进上一章的最后一屏，否则会先看到上一章开头
            Cross::PrevChapter if chapter > 1 => {
                self.replace_at(
                    Route::Reading {
                        book,
                        chapter: chapter - 1,
                    },
                    OpenAt::Bottom,
                    cx,
                );
            }
            _ => {}
        }

        // 翻页/换章都会改变"读到哪了"：胶囊开着的话要立刻跟着变
        self.sync_reader_bar(cx);
    }

    // 把阅读页算出来的 (章标题, 进度) 推给下面那颗胶囊。
    // gpui 没有数据绑定，进度只能靠这条"输出 → 视图"的显式推手
    fn sync_reader_bar(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = self.reader_bar.entity().cloned() else {
            return;
        };
        let (title, percent) = self.reading.read(cx).progress();
        bar.update(cx, |bar, cx| bar.set_progress(title, percent, cx));
    }

    // 焦点是不是还落在"自己人"身上：Root 本身，或者某个还活着的浮层。
    // 只看句柄不看去向——浮层刚打开时这一帧的绘制树里还没有它的节点，
    // 按绘制树判断会把焦点从浮层手里抢回来（Esc 就没人接了）
    fn focus_is_home(&self, window: &Window, cx: &App) -> bool {
        let Some(focused) = window.focused(cx) else {
            return false;
        };
        if focused == self.focus {
            return true;
        }

        [
            self.directory
                .entity()
                .map(|view| view.read(cx).focus_handle(cx)),
            self.paper_picker
                .entity()
                .map(|view| view.read(cx).focus_handle(cx)),
            self.font_picker
                .entity()
                .map(|view| view.read(cx).focus_handle(cx)),
            self.reader_bar
                .entity()
                .map(|view| view.read(cx).focus_handle(cx)),
        ]
        .into_iter()
        .flatten()
        .any(|handle| handle == focused)
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if !self.can_go_back() {
            return;
        }

        self.dismiss_overlays_now(cx);

        self.mutate(cx, |root| {
            root.history.pop();
            root.route = root.history.last().cloned().expect("history never empties");
        });

        // 返回后同样要把新栈顶的参数重新喂给子 view
        let route = self.route.clone();
        self.apply_route_params(&route, cx);
    }
}

// 浮层的开关与退场。两个浮层共用一套流程，差别只有各自的槽位与 CLOSE_MS
impl Root {
    fn dismiss_overlays_now(&mut self, cx: &mut Context<Self>) {
        let had = self.directory.is_open()
            || self.paper_picker.is_open()
            || self.font_picker.is_open()
            || self.reader_bar.is_open();
        self.directory.clear();
        self.paper_picker.clear();
        self.font_picker.clear();
        self.reader_bar.clear();
        if had {
            cx.notify();
        }
    }

    // 播退场动画，时长到了再真正移除
    fn play_dismiss<T: OverlayView>(
        view: Entity<T>,
        cx: &mut Context<Self>,
        finish: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        view.update(cx, |view, cx| view.begin_close(cx));
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(T::CLOSE_MS))
                .await;
            this.update(cx, |root, cx| finish(root, cx)).ok();
        })
        .detach();
    }

    fn toggle_reader_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reader_bar.is_open() {
            self.close_reader_bar(cx);
        } else {
            self.open_reader_bar(window, cx);
        }
    }

    fn open_reader_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reader_bar.is_open() || !matches!(&self.route, Route::Reading { .. }) {
            return;
        }

        // 下面那颗胶囊要的进度从阅读页取，Root 只做搬运
        let (title, percent) = self.reading.read(cx).progress();
        let view = cx.new(|cx| ReaderBar::new(title, percent, cx));
        let subs = vec![
            cx.subscribe_in(&view, window, |this, _view, _: &DismissEvent, _w, cx| {
                this.close_reader_bar(cx)
            }),
            cx.subscribe_in(
                &view,
                window,
                |this, _view, event: &ReaderBarEvent, window, cx| match event {
                    ReaderBarEvent::Back => {
                        this.dismiss_overlays_now(cx);
                        this.back(cx);
                    }
                    ReaderBarEvent::Directory => this.open_directory(window, cx),
                    ReaderBarEvent::Paper => this.open_paper_picker(window, cx),
                    ReaderBarEvent::FontSize => this.open_font_picker(window, cx),
                    ReaderBarEvent::Search => eprintln!("[reader-bar] 搜索（待实现）"),
                },
            ),
        ];

        self.reader_bar.put(view.clone(), subs);
        // track_focus 只登记"能聚焦"，不主动给焦点；不给焦点，Esc 收不到
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn close_reader_bar(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.reader_bar.entity().cloned() else {
            return;
        };
        // 已经在退了，别叠第二个定时器
        if view.read(cx).is_closing() {
            return;
        }
        // 用户系统里关了动效：立即移除，否则会留一层看不见的整屏层继续吃点击
        if cx.reduce_motion() {
            self.reader_bar.clear();
            cx.notify();
            return;
        }

        Self::play_dismiss(view, cx, |root, cx| {
            if root.reader_bar.finish(cx) {
                cx.notify();
            }
        });
    }

    fn open_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Route::Reading { book, chapter } = &self.route else {
            return;
        };
        let (book, chapter) = (book.clone(), *chapter);
        if self.directory.is_open() {
            return;
        }

        // 目录内容从数据源要：书有几百章时，浮层不该自己编一份
        let toc = self.store.toc(book.clone()).unwrap_or_default();

        // 胶囊让位：选章节时不该再叠一个工具条
        self.close_reader_bar(cx);

        let view = cx.new(|cx| DirectoryView::new(chapter, toc, cx));
        let subs = vec![
            cx.subscribe_in(&view, window, |this, _view, _: &DismissEvent, _w, cx| {
                this.close_directory(cx)
            }),
            cx.subscribe_in(
                &view,
                window,
                |this, _view, event: &DirectoryEvent, _w, cx| {
                    let DirectoryEvent::Jump(chapter) = event;
                    this.jump_to(*chapter, cx);
                },
            ),
        ];

        self.directory.put(view.clone(), subs);
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn close_directory(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.directory.entity().cloned() else {
            return;
        };
        if view.read(cx).is_closing() {
            return;
        }
        if cx.reduce_motion() {
            self.directory.clear();
            cx.notify();
            return;
        }

        Self::play_dismiss(view, cx, |root, cx| {
            if root.directory.finish(cx) {
                cx.notify();
            }
        });
    }

    fn jump_to(&mut self, chapter: u32, cx: &mut Context<Self>) {
        let Route::Reading { book, .. } = &self.route else {
            return;
        };
        let book = book.clone();

        self.close_directory(cx);
        self.replace(Route::Reading { book, chapter }, cx);
    }

    fn open_paper_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.paper_picker.is_open() || !matches!(&self.route, Route::Reading { .. }) {
            return;
        }

        // 胶囊让位：选纸时不该同时压着工具条
        self.close_reader_bar(cx);

        let view = cx.new(|cx| PaperPicker::new(self.paper, cx));
        let subs = vec![
            cx.subscribe_in(&view, window, |this, _view, _: &DismissEvent, _w, cx| {
                this.close_paper_picker(cx)
            }),
            cx.subscribe_in(&view, window, |this, _view, event: &PaperEvent, _w, cx| {
                let PaperEvent::Pick(kind) = event;
                this.pick_paper(*kind, cx);
            }),
        ];

        self.paper_picker.put(view.clone(), subs);
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn close_paper_picker(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.paper_picker.entity().cloned() else {
            return;
        };
        if view.read(cx).is_closing() {
            return;
        }
        if cx.reduce_motion() {
            self.paper_picker.clear();
            cx.notify();
            return;
        }

        Self::play_dismiss(view, cx, |root, cx| {
            if root.paper_picker.finish(cx) {
                cx.notify();
            }
        });
    }

    // 换纸：Root 记一份给下次进阅读页用，ReadingView 自己立刻重绘
    fn pick_paper(&mut self, kind: PaperKind, cx: &mut Context<Self>) {
        if self.paper != kind {
            self.mutate(cx, |root| root.paper = kind);
            self.reading.update(cx, |view, cx| view.set_paper(kind, cx));
        }
        self.close_paper_picker(cx);
    }

    fn open_font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.font_picker.is_open() || !matches!(&self.route, Route::Reading { .. }) {
            return;
        }

        // 胶囊让位：拖滑杆时不该还压着工具条
        self.close_reader_bar(cx);

        let view = cx.new(|cx| FontSizePicker::new(self.font_size, cx));
        let subs = vec![
            cx.subscribe_in(&view, window, |this, _view, _: &DismissEvent, _w, cx| {
                this.close_font_picker(cx)
            }),
            cx.subscribe_in(
                &view,
                window,
                |this, _view, event: &FontSizeEvent, _w, cx| {
                    let FontSizeEvent::Set(size) = event;
                    this.apply_font_size(*size, cx);
                },
            ),
        ];

        self.font_picker.put(view.clone(), subs);
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn close_font_picker(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.font_picker.entity().cloned() else {
            return;
        };
        if view.read(cx).is_closing() {
            return;
        }
        if cx.reduce_motion() {
            self.font_picker.clear();
            cx.notify();
            return;
        }

        Self::play_dismiss(view, cx, |root, cx| {
            if root.font_picker.finish(cx) {
                cx.notify();
            }
        });
    }

    // 拖滑杆时面板不关：字号是边拖边看的，关掉就没法调了
    fn apply_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        if (self.font_size - size).abs() < f32::EPSILON {
            return;
        }
        self.mutate(cx, |root| root.font_size = size);
        self.reading
            .update(cx, |view, cx| view.set_font_size(size, cx));
        // 字号变了行表就变了，行号会移动 → 进度也可能微调，胶囊要跟着走
        self.sync_reader_bar(cx);
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 这一帧画的是哪一版。测试比对它和 rev，能发现"改了状态却没走到这里"
        self.seen_rev = self.rev;

        // gpui 没有"焦点栈"：浮层（胶囊、字号、纸样、目录）被移除后，窗口的焦点
        // 仍然指着那个已经不存在的元素，键盘事件就落到窗口根节点上，
        // 表现成"改完字号、关掉浮层之后，翻页快捷键有时不灵"。
        // 所以每帧校一次：焦点既不在 Root 也不在任何还开着的浮层上，就收回 Root
        if !self.focus_is_home(window, cx) {
            window.focus(&self.focus, cx);
        }

        let theme = theme::shell();

        // 两种 view 类型不同，先擦成 AnyElement 再分支
        let body = match &self.route {
            Route::Shelf => self.shelf.clone().into_any_element(),
            Route::Reading { .. } => self.reading.clone().into_any_element(),
        };

        let mut content = div()
            // 浮层都靠 absolute + size_full 挂在 content 上：content 的高度必须是"确定值"，
            // 否则在真实窗口里浮层会被算成 0 尺寸、整层不绘制（测试环境仍能报出 bounds，很难发现）。
            // flex_1 只给了"能长"，min_h(0) 才让它的高度成为定值
            .relative()
            .flex_1()
            .min_h(gpui::px(0.))
            .w_full()
            .flex()
            .flex_col()
            // 底色只给内容区：根节点一铺，Mica / vibrancy 就被整片盖住
            .bg(theme.bg)
            .text_color(theme.text)
            .child(body);

        // 层序按绘制顺序：抽屉在最下，纸样居中，胶囊在最上
        if let Some(directory) = self.directory.entity() {
            content = content.child(directory.clone());
        }
        if let Some(picker) = self.paper_picker.entity() {
            content = content.child(picker.clone());
        }
        if let Some(picker) = self.font_picker.entity() {
            content = content.child(picker.clone());
        }
        if let Some(bar) = self.reader_bar.entity() {
            content = content.child(bar.clone());
        }

        let focus = self.focus.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(FONT_FAMILY)
            // 键盘翻页：焦点在 Root 上时，左右方向键与 A/D 都能翻。
            // 浮层自己拿焦点时事件照样冒泡到这里，所以开胶囊也还能翻页
            .track_focus(&focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let keys = ev.keystroke.modifiers;
                if keys.control || keys.alt || keys.platform {
                    return;
                }
                if !matches!(&this.route, Route::Reading { .. }) {
                    return;
                }
                match ev.keystroke.key.as_str() {
                    "left" | "a" => this.turn_reading_page(false, window, cx),
                    "right" | "d" => this.turn_reading_page(true, window, cx),
                    _ => {}
                }
            }))
            // 标题栏在 Windows / macOS 上是自绘的，在 Web 上是 0 高度
            .child(chrome::titlebar(window))
            .child(content)
    }
}

fn open_root(cx: &mut App) {
    cx.text_system()
        .add_fonts(assets::fonts())
        .expect("failed to load bundled fonts");

    chrome::install_app_menu(cx);

    let options = chrome::window_options(cx);
    cx.open_window(options, |window, cx| cx.new(|cx| Root::new(window, cx)))
        .unwrap();
    cx.activate(true);
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    application().with_assets(Assets).run(open_root);
}

// Web 端：由浏览器驱动帧，所以用 run_embedded。
// 它返回的句柄必须一直持有，drop 掉整个 app 就没了
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use std::cell::RefCell;

    thread_local! {
        static APP: RefCell<Option<gpui::ApplicationHandle>> = RefCell::new(None);
    }

    gpui_platform::web_init();
    let handle = application().with_assets(Assets).run_embedded(open_root);
    APP.with(|cell| *cell.borrow_mut() = Some(handle));
}

#[cfg(test)]
mod tests {
    use gpui::{
        Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, WindowHandle, px,
        size,
    };

    use super::*;
    use crate::route::BookId;

    // 取某个 selector 的中心点，没画出来就 panic 并报出是谁
    fn center_of(cx: &mut VisualTestContext, id: &'static str) -> Point<Pixels> {
        cx.debug_bounds(id)
            .unwrap_or_else(|| panic!("{id} was not drawn"))
            .center()
    }

    // (路由, 阅读页拿到的书, 提交版本, 绘制版本)
    fn snapshot(
        cx: &VisualTestContext,
        handle: WindowHandle<Root>,
    ) -> (Route, Option<BookId>, u64, u64) {
        cx.read(|app| {
            let root = handle.read(app).expect("root view is gone");
            (
                root.route.clone(),
                root.reading.read(app).book(),
                root.rev,
                root.seen_rev,
            )
        })
    }

    fn history_len(cx: &VisualTestContext, handle: WindowHandle<Root>) -> usize {
        cx.read(|app| handle.read(app).expect("root is gone").history.len())
    }

    fn paper_of(cx: &VisualTestContext, handle: WindowHandle<Root>) -> PaperKind {
        cx.read(|app| {
            handle
                .read(app)
                .expect("root is gone")
                .reading
                .read(app)
                .paper()
        })
    }

    // 关掉动效再开窗：headless 里推不动动画帧，布局会停在起始位置，点不到目标
    fn open_app(cx: &mut TestAppContext) -> (WindowHandle<Root>, VisualTestContext) {
        open_app_sized(cx, size(px(1280.), px(720.)))
    }

    // 需要多页的测试用矮窗口：假书一章就十几行，720 高刚好一页放得下
    fn open_app_sized(
        cx: &mut TestAppContext,
        window_size: gpui::Size<Pixels>,
    ) -> (WindowHandle<Root>, VisualTestContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        // 分页要真量行数：没有字体的话 shape_text 只能退回"每段一行"
        cx.update(|cx| {
            cx.text_system()
                .add_fonts(crate::assets::fonts())
                .expect("failed to load bundled fonts");
        });
        let handle = cx.open_window(window_size, Root::new);
        let visual = VisualTestContext::from_window(handle.into(), cx);
        visual.run_until_parked();
        (handle, visual)
    }

    // 进入阅读页并弹出胶囊，供下面几条测试复用
    fn open_reading_and_bar(cx: &mut VisualTestContext) {
        let target = center_of(cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(cx, "zone-center");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
    }

    // 再点胶囊里的"目录"，进入抽屉
    fn open_reading_and_directory(cx: &mut VisualTestContext) {
        open_reading_and_bar(cx);
        let target = center_of(cx, "reader-directory");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
    }

    // 默认只有正文：胶囊、抽屉、返回都不该露面
    #[gpui::test]
    fn reading_page_starts_without_any_chrome(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);

        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert!(cx.debug_bounds("reading-page").is_some(), "没切到阅读页");
        assert!(cx.debug_bounds("zone-center").is_some(), "热区没铺上");
        assert!(cx.debug_bounds("reader-bar").is_none(), "胶囊不该默认出现");
        assert!(cx.debug_bounds("directory-scrim").is_none());

        let (route, book, rev, seen) = snapshot(&cx, handle);
        assert!(
            matches!(route, Route::Reading { chapter: 1, .. }),
            "点第一本书应进第 1 章，实际 {route:?}"
        );
        assert!(book.is_some(), "路由变了，但子 view 没拿到参数");
        assert_eq!((rev, seen), (1, 1), "状态变了，但这一版没被画出来");
    }

    // 点中间热区弹胶囊，胶囊里的返回直接回书库
    #[gpui::test]
    fn center_zone_opens_the_bar_and_back_returns_to_shelf(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);

        assert!(
            cx.debug_bounds("reader-bar").is_some(),
            "点中间热区没弹胶囊"
        );

        let target = center_of(&mut cx, "reader-back");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert!(cx.debug_bounds("shelf-page").is_some(), "返回没回书库");
        assert!(
            cx.debug_bounds("reader-bar").is_none(),
            "回书库后胶囊该没了"
        );
        assert_eq!(snapshot(&cx, handle).0, Route::Shelf);
        assert_eq!(history_len(&cx, handle), 1, "历史栈应该只剩书库");
    }

    // 再点一次中间热区应该收起胶囊（toggle）
    #[gpui::test]
    fn center_zone_toggles_the_bar(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);
        assert!(cx.debug_bounds("reader-bar").is_some());

        // 胶囊挡住了下半屏，点上方中间区域
        let target = cx
            .debug_bounds("zone-center")
            .expect("zone not drawn")
            .origin
            + gpui::point(px(400.), px(40.));
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("reader-bar").is_none(),
            "再点一次中间热区应收起胶囊"
        );
    }

    // 点胶囊的遮罩层也能收起
    #[gpui::test]
    fn clicking_outside_the_bar_dismisses_it(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);
        assert!(cx.debug_bounds("reader-bar").is_some());

        let clear = center_of(&mut cx, "reader-bar-clear");
        cx.simulate_click(clear, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("reader-bar").is_none(),
            "点空白处没收起胶囊"
        );
    }

    // 胶囊里的"目录"打开抽屉，并把胶囊让开
    #[gpui::test]
    fn bar_directory_opens_the_drawer(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_directory(&mut cx);

        assert!(
            cx.debug_bounds("directory-scrim").is_some(),
            "点目录没开抽屉"
        );
        assert!(
            cx.debug_bounds("reader-bar").is_none(),
            "开抽屉时胶囊该让位"
        );
        assert!(
            cx.debug_bounds("chapter-list").is_some(),
            "章节列表没画出来"
        );
    }

    // 跳章是"就地替换"当前页：历史长度不变，返回直接回书库
    #[gpui::test]
    fn jumping_a_chapter_replaces_the_current_entry(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        open_reading_and_directory(&mut cx);

        let target = center_of(&mut cx, "chapter-2");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_none(),
            "选完章该关掉目录"
        );
        let (route, book, rev, seen) = snapshot(&cx, handle);
        assert!(
            matches!(route, Route::Reading { chapter: 2, .. }),
            "跳章后路由没变：{route:?}"
        );
        assert!(book.is_some(), "跳章后子 view 应拿到书");
        assert_eq!((rev, seen), (2, 2), "跳章这一版没被画出来");
        assert_eq!(history_len(&cx, handle), 2, "跳章不该往历史里压新的一项");

        // 返回得先把胶囊叫出来
        let target = center_of(&mut cx, "zone-center");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "reader-back");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert_eq!(snapshot(&cx, handle).0, Route::Shelf, "返回应直接回书库");
    }

    #[gpui::test]
    fn clicking_the_scrim_dismisses_the_directory(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        open_reading_and_directory(&mut cx);

        // 遮罩中心落在面板右侧空白处
        let scrim = center_of(&mut cx, "directory-scrim");
        cx.simulate_click(scrim, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_none(),
            "点外部没关掉目录"
        );
        assert!(
            cx.debug_bounds("reading-page").is_some(),
            "关掉目录后应仍在阅读页"
        );
        assert!(
            matches!(snapshot(&cx, handle).0, Route::Reading { chapter: 1, .. }),
            "关掉目录后应仍在第 1 章"
        );
    }

    // occlude 生效：点面板里面的空白不该把浮层关掉
    #[gpui::test]
    fn clicking_inside_the_panel_keeps_it_open(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_directory(&mut cx);

        let panel = cx.debug_bounds("directory-panel").expect("panel not drawn");
        let inside = gpui::point(
            panel.origin.x + panel.size.width - px(8.),
            panel.origin.y + px(8.),
        );
        cx.simulate_click(inside, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_some(),
            "点面板内部不该关掉浮层（occlude 丢了）"
        );
    }

    // 打开时给了焦点，Esc 才能收到
    #[gpui::test]
    fn escape_closes_the_directory(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_directory(&mut cx);
        assert!(cx.debug_bounds("directory-scrim").is_some(), "目录没打开");

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_none(),
            "Esc 没关掉目录（多半是打开时没给焦点）"
        );
        assert!(
            cx.debug_bounds("reading-page").is_some(),
            "关掉目录后应仍在阅读页"
        );
    }

    // 胶囊里的"纸张"打开纸样面板，并把胶囊让开
    #[gpui::test]
    fn bar_paper_opens_the_picker(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);

        let target = center_of(&mut cx, "reader-paper");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("paper-picker").is_some(),
            "点纸张没开纸样面板"
        );
        assert!(
            cx.debug_bounds("reader-bar").is_none(),
            "开纸样面板时胶囊该让位"
        );
        // 三张纸都得在，缺一张就说明预设列表和画面脱钩了
        for code in ["graphite", "sepia", "rice"] {
            let id = match code {
                "graphite" => "paper-graphite",
                "sepia" => "paper-sepia",
                _ => "paper-rice",
            };
            assert!(cx.debug_bounds(id).is_some(), "{} 的纸样没画出来", code);
        }
    }

    // 选中一张纸：面板收起，阅读页换成那张纸，纸纹层重新铺
    #[gpui::test]
    fn picking_a_paper_repaints_the_page(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);
        let target = center_of(&mut cx, "reader-paper");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert_eq!(paper_of(&cx, handle), PaperKind::Graphite, "默认该是石墨");

        let target = center_of(&mut cx, "paper-rice");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert_eq!(paper_of(&cx, handle), PaperKind::Rice, "选了宣纸没生效");
        assert!(
            cx.debug_bounds("paper-picker").is_none(),
            "选完纸面板该收起"
        );
        assert!(cx.debug_bounds("paper-grain").is_some(), "纸纹层没画出来");
        assert!(
            cx.debug_bounds("reading-page").is_some(),
            "换纸不该离开阅读页"
        );
    }

    // 换纸不属于路由：跳章之后还是同一张纸
    #[gpui::test]
    fn paper_survives_chapter_jumps(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);
        let target = center_of(&mut cx, "reader-paper");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "paper-sepia");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(paper_of(&cx, handle), PaperKind::Sepia);

        // 选完纸胶囊与面板都收了，重新叫出胶囊再开目录
        let target = center_of(&mut cx, "zone-center");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "reader-directory");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let target = center_of(&mut cx, "chapter-2");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert_eq!(
            paper_of(&cx, handle),
            PaperKind::Sepia,
            "跳章把纸重置了，说明纸被当成路由参数"
        );
    }

    // 点纸样面板外面能收起
    #[gpui::test]
    fn clicking_outside_the_picker_dismisses_it(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);
        let target = center_of(&mut cx, "reader-paper");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("paper-picker").is_some());

        let clear = center_of(&mut cx, "paper-picker-clear");
        cx.simulate_click(clear, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("paper-picker").is_none(),
            "点空白处没收起纸样面板"
        );
    }

    // 退场要真播完才移除。这条不开 reduce_motion，走默认路径
    #[gpui::test]
    fn closing_the_directory_waits_for_the_animation(cx: &mut TestAppContext) {
        let handle = cx.open_window(size(px(1280.), px(720.)), Root::new);
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();

        // 书卡位置固定，热区铺满整个阅读区，都不受动画影响
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "zone-center");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "reader-directory");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("directory-scrim").is_some(), "目录没打开");

        let scrim = center_of(&mut cx, "directory-scrim");
        cx.simulate_click(scrim, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_some(),
            "点遮罩应先进退场动画，不该立即消失"
        );

        cx.executor()
            .advance_clock(Duration::from_millis(DirectoryView::CLOSE_MS + 40));
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_none(),
            "动画时长到了，浮层应该被移除"
        );
        assert!(cx.debug_bounds("reading-page").is_some(), "应仍在阅读页");
    }

    // (书, 章号, 段数)：验证"数据真的进了视图"，而不只是路由变了
    fn reading_state(
        cx: &VisualTestContext,
        handle: WindowHandle<Root>,
    ) -> (Option<BookId>, u32, usize) {
        cx.read(|app| {
            let view = handle.read(app).expect("root is gone").reading.read(app);
            (view.book(), view.chapter(), view.paragraph_count())
        })
    }

    fn toc_len(cx: &VisualTestContext, handle: WindowHandle<Root>) -> usize {
        cx.read(|app| {
            let root = handle.read(app).expect("root is gone");
            let Route::Reading { book, .. } = &root.route else {
                panic!("不在阅读页");
            };
            root.store.toc(book.clone()).map_or(0, |toc| toc.len())
        })
    }

    fn opening_directory_len(cx: &VisualTestContext, handle: WindowHandle<Root>) -> usize {
        cx.read(|app| {
            let root = handle.read(app).expect("root is gone");
            root.directory
                .entity()
                .expect("目录没打开")
                .read(app)
                .entry_count()
        })
    }

    // 书库列的是数据源里的书，不是写死的三本
    #[gpui::test]
    fn shelf_lists_every_book_from_the_store(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);

        let expected = cx.read(|app| handle.read(app).expect("root is gone").store.books().len());
        assert_eq!(
            cx.read(|app| handle
                .read(app)
                .expect("root is gone")
                .shelf
                .read(app)
                .book_count()),
            expected,
            "书库条数和数据源对不上"
        );
        assert!(cx.debug_bounds("book-1").is_some(), "第一张卡没画出来");
        assert!(cx.debug_bounds("book-4").is_some(), "第四张卡没画出来");
    }

    // 进阅读页那一刻，正文就该是第 1 章的真文本
    #[gpui::test]
    fn reading_page_carries_the_first_chapter_text(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let (book, chapter, paragraphs) = reading_state(&cx, handle);
        assert!(book.is_some(), "阅读页没拿到书");
        assert_eq!(chapter, 1, "新开的书应停在第 1 章");
        assert!(paragraphs >= 3, "正文没铺进来，只有 {paragraphs} 段");
        assert!(
            cx.debug_bounds("reading-column").is_some(),
            "正文栏没画出来"
        );
    }

    // 目录条数必须等于这本书的 toc，多一条就是还在用占位
    #[gpui::test]
    fn directory_lists_the_real_toc(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        open_reading_and_directory(&mut cx);

        assert_eq!(
            opening_directory_len(&cx, handle),
            toc_len(&cx, handle),
            "目录条数和 toc 对不上"
        );
        assert!(cx.debug_bounds("chapter-1").is_some(), "第 1 章不在目录里");
    }

    // 跳章换的是正文：章号变、段数变、栏还在
    #[gpui::test]
    fn jumping_a_chapter_swaps_the_text(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        open_reading_and_directory(&mut cx);

        let before = reading_state(&cx, handle).2;

        let target = center_of(&mut cx, "chapter-3");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let (_, chapter, after) = reading_state(&cx, handle);
        assert_eq!(chapter, 3);
        assert_ne!(after, before, "跳了章但正文没换");
        assert!(cx.debug_bounds("reading-column").is_some(), "正文栏丢了");
    }

    // 正文占满宽度，只留内边距：不为不同窗口尺寸做栏宽适配
    #[gpui::test]
    fn the_column_fills_the_width_with_padding_only(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let page = cx.debug_bounds("reading-page").expect("阅读页没画出来");
        let column = cx.debug_bounds("reading-column").expect("正文栏没画出来");
        assert!(
            (column.origin.x - px(40.)).abs() < px(1.),
            "左边距不是 40（x = {}）",
            column.origin.x
        );
        assert!(
            (page.size.width - column.size.width - px(80.)).abs() < px(1.),
            "正文栏没铺满：栏宽 {} / 窗口 {}",
            column.size.width,
            page.size.width
        );
    }

    // 点中间热区出来的是两颗胶囊：上面放操作，下面放整本进度
    #[gpui::test]
    fn center_zone_opens_both_pills(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);

        let top = cx.debug_bounds("reader-bar").expect("上面那颗没出来");
        let bottom = cx
            .debug_bounds("reader-bar-progress")
            .expect("进度那颗没出来");
        assert!(top.origin.y < bottom.origin.y, "进度胶囊应该在上面那颗下面");
        assert!(
            bottom.origin.y + bottom.size.height <= px(720.),
            "进度胶囊掉到窗口外面了"
        );
    }

    // 进度按字节算：章越往后越大，且章内翻页也会缓慢前进
    #[gpui::test]
    fn progress_tracks_bytes_not_chapters(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        let book = first_book(&cx, handle);
        jump_to_chapter(&mut cx, handle, book.clone(), 1);
        let first = reading_percent(&cx, handle);

        jump_to_chapter(&mut cx, handle, book, 3);
        let third = reading_percent(&cx, handle);
        assert!(
            third > first,
            "第 3 章的进度该比第 1 章大：{first} -> {third}"
        );
        assert!(
            (0.05..0.95).contains(&third),
            "第 3 章不该落在两端，实际 {third}"
        );
    }

    fn first_book(cx: &VisualTestContext, handle: WindowHandle<Root>) -> BookId {
        cx.read(|app| {
            handle
                .read(app)
                .expect("root is gone")
                .store
                .books()
                .first()
                .expect("store has no books")
                .id
                .clone()
        })
    }

    fn reading_percent(cx: &VisualTestContext, handle: WindowHandle<Root>) -> f32 {
        cx.read(|app| {
            handle
                .read(app)
                .expect("root is gone")
                .reading
                .read(app)
                .progress_percent()
        })
    }

    // (窗口顶部行号, 已量到的行数, 一屏行数, 顶部行首字节)
    fn view_pos(cx: &VisualTestContext, handle: WindowHandle<Root>) -> (usize, usize, usize, u32) {
        cx.read(|app| {
            let view = handle.read(app).expect("root is gone").reading.read(app);
            (
                view.window().row_start,
                view.row_count(),
                view.window().row_count,
                view.top_byte(),
            )
        })
    }

    // 左右热区翻页：右热区往后、左热区往前，到边界就停
    #[gpui::test]
    fn side_zones_turn_pages(cx: &mut TestAppContext) {
        // 矮窗口让一屏只放两行，短章也能翻好几屏
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
        let (book, chapter) = longest_chapter(&cx, handle);
        jump_to_chapter(&mut cx, handle, book, chapter);

        let (start, total, step, _) = view_pos(&cx, handle);
        assert_eq!(start, 0, "进章应从第一行开始");
        assert!(total > step * 2, "这一章只量到 {total} 行，测不出翻页");

        let right = center_of(&mut cx, "zone-right");
        cx.simulate_click(right, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(view_pos(&cx, handle).0, step, "点右热区没往下走一屏");
        // 热区必须 occlude：否则同一次 mouse_down 会连中间热区一起触发，顺手把胶囊叫出来
        assert!(
            cx.debug_bounds("reader-bar").is_none(),
            "点边侧热区不该弹出胶囊"
        );

        let left = center_of(&mut cx, "zone-left");
        cx.simulate_click(left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(view_pos(&cx, handle).0, 0, "点左热区没翻回上一屏");
    }

    // 找一个足够长的一章：短章一翻页就换章，测不出"章内翻页"本身
    fn longest_chapter(cx: &VisualTestContext, handle: WindowHandle<Root>) -> (BookId, u32) {
        cx.read(|app| {
            let root = handle.read(app).expect("root is gone");
            let book = root.store.books()[3].id.clone();
            let toc = root.store.toc(book.clone()).expect("toc");
            let mut best = (1u32, 0usize);
            for (number, _) in toc {
                if let Some(chapter) = root.store.chapter(book.clone(), number) {
                    let len = (chapter.body.end - chapter.body.start) as usize;
                    if len > best.1 {
                        best = (number, len);
                    }
                }
            }
            (book, best.0)
        })
    }

    // 直接改路由，省掉"点卡片 → 点目录"两步
    fn jump_to_chapter(
        cx: &mut VisualTestContext,
        handle: WindowHandle<Root>,
        book: BookId,
        chapter: u32,
    ) {
        handle
            .update(&mut cx.cx, |root, window, cx| {
                root.replace(Route::Reading { book, chapter }, cx);
                // 真机上"进阅读页"是由点击触发的，会顺手把焦点收到 Root；测试里要自己补
                window.focus(&root.focus, cx);
            })
            .ok();
        cx.run_until_parked();
    }

    // 换章要回到第一屏：行号是"这一章的第几行"，不能跨章沿用
    #[gpui::test]
    fn changing_chapter_resets_the_window(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
        let (book, chapter) = longest_chapter(&cx, handle);
        jump_to_chapter(&mut cx, handle, book.clone(), chapter);

        let right = center_of(&mut cx, "zone-right");
        cx.simulate_click(right, Modifiers::none());
        cx.run_until_parked();
        assert!(view_pos(&cx, handle).0 > 0, "没翻页，后面的断言没意义");

        jump_to_chapter(&mut cx, handle, book, 1);

        assert_eq!(view_pos(&cx, handle).0, 0, "换章后行号没归零");
    }

    // 页边界要落在"上内边距 + 整行"处：裁早了少一行，裁晚了会漏到页外
    #[gpui::test]
    fn the_page_is_clipped_at_its_bottom_padding(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let body = cx.debug_bounds("zone-center").expect("正文区没画出来");
        let clip = cx.debug_bounds("reading-clip").expect("页边界容器没画出来");
        // 裁切框从正文区顶部下移了上内边距，所以要量它的下边缘
        let clip_bottom =
            f32::from(clip.origin.y) - f32::from(body.origin.y) + f32::from(clip.size.height);
        let expected = cx.read(|app| {
            handle
                .read(app)
                .expect("root is gone")
                .reading
                .read(app)
                .page_height()
        });
        assert!(
            clip_bottom <= f32::from(body.size.height) + 1.,
            "页下边缘 {clip_bottom} 超过了正文区 {}",
            f32::from(body.size.height)
        );
        assert!(
            (clip_bottom - expected).abs() < 1.,
            "页下边缘 {clip_bottom} 该正好等于 上内边距 + 整行 {expected}"
        );
    }

    // 段落的真实几何必须等于它在行表里的位置：段高按行数算，段间留白算一行。
    // 少算一行，画面就会比模型往上跑，最后一整行被裁掉（曾经就是这么出 bug 的）
    #[gpui::test]
    fn paragraph_geometry_matches_the_row_table(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let clip = cx.debug_bounds("reading-clip").expect("页边界容器没画出来");
        let (line_px, row_start, rows, starts) = cx.read(|app| {
            let view = handle.read(app).expect("root is gone").reading.read(app);
            let starts = (0..view.paragraph_count())
                .map(|index| view.paragraph_start(index))
                .collect::<Vec<_>>();
            (
                view.line_px_for_probe(),
                view.window().row_start,
                view.row_bytes().to_vec(),
                starts,
            )
        });

        let clip_top = f32::from(clip.origin.y);
        let mut checked = 0;
        for (index, start) in starts.iter().enumerate() {
            let Some(row) = rows.iter().position(|byte| byte == start) else {
                // 这一屏还没量到它
                break;
            };
            let next = starts
                .iter()
                .skip(index + 1)
                .find_map(|byte| rows.iter().position(|row| row == byte))
                .unwrap_or(rows.len());

            let selector: &'static str = Box::leak(format!("para-{index}").into_boxed_str());
            let bounds = cx.debug_bounds(selector).expect("段落没画出来");
            let top = f32::from(bounds.origin.y) - clip_top;
            let expected_top = (row as f32 - row_start as f32) * line_px;
            assert!(
                (top - expected_top).abs() < 1.,
                "第 {index} 段顶部在 {top}，行表算出来是 {expected_top}"
            );
            let height = f32::from(bounds.size.height);
            let expected_height = (next - row) as f32 * line_px;
            assert!(
                (height - expected_height).abs() < 1.,
                "第 {index} 段高 {height}，行表算出来是 {expected_height}"
            );
            checked += 1;
        }
        assert!(checked >= 3, "只核对了 {checked} 段，测不出几何错位");
    }

    // 浮层关掉之后，焦点不能留在一个已经不存在的元素上：
    // 那样键盘事件会落到窗口根节点，翻页快捷键就"有时"失灵
    #[gpui::test]
    fn shortcuts_survive_an_overlay_closing(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
        let (book, chapter) = longest_chapter(&cx, handle);
        jump_to_chapter(&mut cx, handle, book, chapter);
        let (start, _, step, _) = view_pos(&cx, handle);

        // 胶囊 → 字号浮层：浮层会主动把焦点抢过去
        let target = center_of(&mut cx, "zone-center");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "reader-font");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("font-picker").is_some(), "字号浮层没打开");

        // 点遮罩左上角关掉它，等退场动画走完，浮层真被移除
        let clear = cx.debug_bounds("font-picker-clear").expect("遮罩没画出来");
        cx.simulate_click(
            gpui::point(clear.origin.x + px(6.), clear.origin.y + px(6.)),
            Modifiers::none(),
        );
        cx.run_until_parked();
        cx.executor()
            .advance_clock(Duration::from_millis(FontSizePicker::CLOSE_MS + 40));
        cx.run_until_parked();
        assert!(cx.debug_bounds("font-picker").is_none(), "字号浮层没被移除");

        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        assert_eq!(
            view_pos(&cx, handle).0,
            start + step,
            "浮层关掉之后快捷键就翻不动了"
        );
    }

    // 键盘翻页：左右方向键与 A/D 都要能用，且不能在书库页瞎翻
    #[gpui::test]
    fn keyboard_keys_turn_pages(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));

        // 书库页按键不该有任何反应
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("shelf-page").is_some(),
            "书库页被按键带走了"
        );

        let (book, chapter) = longest_chapter(&cx, handle);
        jump_to_chapter(&mut cx, handle, book, chapter);
        let (start, total, step, _) = view_pos(&cx, handle);
        assert!(total > step * 2, "这一章不够长，测不出按键翻页");

        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        assert_eq!(view_pos(&cx, handle).0, start + step, "方向键右没翻页");

        cx.simulate_keystrokes("d");
        cx.run_until_parked();
        assert_eq!(view_pos(&cx, handle).0, start + step * 2, "D 没翻页");

        cx.simulate_keystrokes("left");
        cx.run_until_parked();
        assert_eq!(view_pos(&cx, handle).0, start + step, "方向键左没翻回去");

        cx.simulate_keystrokes("a");
        cx.run_until_parked();
        assert_eq!(view_pos(&cx, handle).0, start, "A 没翻回去");

        // 按键翻页也不该顺手弹出胶囊
        assert!(
            cx.debug_bounds("reader-bar").is_none(),
            "按键翻页不该弹出胶囊"
        );
    }

    // 翻到章末再往后：进下一章的第一屏，历史栈不增长（返回仍回书库）
    #[gpui::test]
    fn the_last_screen_leads_into_the_next_chapter(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        // 一路往后翻，直到换章（矮窗口一屏两行，章一长就要翻很多次）
        let mut guard = 0;
        loop {
            let right = center_of(&mut cx, "zone-right");
            cx.simulate_click(right, Modifiers::none());
            cx.run_until_parked();
            guard += 1;
            let chapter_number = match snapshot(&cx, handle).0 {
                Route::Reading { chapter, .. } => chapter,
                Route::Shelf => panic!("翻页翻回书库了"),
            };
            if chapter_number == 2 {
                break;
            }
            assert!(guard < 500, "翻了 {guard} 次还没换章");
        }

        let (start, _, _, top) = view_pos(&cx, handle);
        assert_eq!(start, 0, "进下一章应从第一行开始");
        // 章内第 0 字节可能不是第 0 个字符（正文开头常有空行），所以比的是"第一行的行首"
        let first_row = cx.read(|app| {
            let view = handle.read(app).expect("root is gone").reading.read(app);
            view.row_bytes().first().copied().unwrap_or(0)
        });
        assert_eq!(top, first_row, "进下一章顶部应是章内第一行的行首");
        assert_eq!(
            history_len(&cx, handle),
            2,
            "翻页换章不该往历史里压新的一项"
        );
    }

    // 在章首往回翻：进上一章的最后一屏（底对齐），而不是上一章开头
    #[gpui::test]
    fn going_back_lands_on_the_last_screen_of_the_previous_chapter(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        // 先翻到第 2 章
        loop {
            let right = center_of(&mut cx, "zone-right");
            cx.simulate_click(right, Modifiers::none());
            cx.run_until_parked();
            if matches!(snapshot(&cx, handle).0, Route::Reading { chapter: 2, .. }) {
                break;
            }
        }

        let left = center_of(&mut cx, "zone-left");
        cx.simulate_click(left, Modifiers::none());
        cx.run_until_parked();

        assert!(
            matches!(snapshot(&cx, handle).0, Route::Reading { chapter: 1, .. }),
            "章首往回翻没回到上一章"
        );
        let (start, total, step, top) = view_pos(&cx, handle);
        assert!(top > 0, "回到上一章应落在末尾，而不是第 0 字节");
        // 落点必须是"顺读时的最后一屏"：按同一套步进取整，
        // 这样末尾那几行留白的短页也能原样回来（A → B → A 画面一致）
        let expected = total.saturating_sub(1) / step * step;
        assert_eq!(
            start, expected,
            "上一章没落在最后一屏：start={start}, total={total}, step={step}"
        );
    }

    // 章末短页要能原样回来：末尾只有几行、其余留白，翻过去再翻回来还是同一屏
    #[gpui::test]
    fn a_short_tail_page_survives_the_round_trip(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(300.)));
        let (book, chapter) = longest_chapter(&cx, handle);
        jump_to_chapter(&mut cx, handle, book, chapter);

        let (_, total, step, _) = view_pos(&cx, handle);
        assert!(step >= 2, "一屏只有 {step} 行，测不出尾页");
        assert!(total > step, "这一章还不够一屏，没有尾页");
        assert_ne!(
            total % step,
            0,
            "这一章正好整除，没有短尾页（{total} % {step}）"
        );

        // 一路往后翻进下一章，记下上一章最后那一屏
        let mut guard = 0;
        loop {
            let right = center_of(&mut cx, "zone-right");
            cx.simulate_click(right, Modifiers::none());
            cx.run_until_parked();
            guard += 1;
            let now = snapshot(&cx, handle).0;
            assert!(matches!(now, Route::Reading { .. }), "翻页翻回书库了");
            if matches!(now, Route::Reading { chapter: c, .. } if c != chapter) {
                break;
            }
            assert!(guard < 30, "翻了 {guard} 次还没换章");
        }

        let left = center_of(&mut cx, "zone-left");
        cx.simulate_click(left, Modifiers::none());
        cx.run_until_parked();

        let (start, total, step, _) = view_pos(&cx, handle);
        let expected = total.saturating_sub(1) / step * step;
        assert_eq!(
            start, expected,
            "回程没落在同一屏：start={start}, expected={expected}"
        );
        // 尾页只有几行：窗口起点之后的行数应当少于整屏（除非正好整除）
        assert!(
            total - start <= step,
            "尾页本该只剩几行，实际 start={start}, total={total}"
        );
    }

    fn font_size_of(cx: &VisualTestContext, handle: WindowHandle<Root>) -> f32 {
        cx.read(|app| {
            handle
                .read(app)
                .expect("root is gone")
                .reading
                .read(app)
                .font_size()
        })
    }

    // 胶囊里的"字号"打开滑杆面板，并把胶囊让开
    #[gpui::test]
    fn bar_font_button_opens_the_picker(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        open_reading_and_bar(&mut cx);

        let target = center_of(&mut cx, "reader-font");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("font-picker").is_some(),
            "点字号没开滑杆面板"
        );
        assert!(cx.debug_bounds("font-slider").is_some(), "滑杆没画出来");
        assert!(cx.debug_bounds("font-value").is_some(), "字号数值没画出来");
        assert!(
            cx.debug_bounds("reader-bar").is_none(),
            "开字号面板时胶囊该让位"
        );
    }

    // 拖到滑杆最右边：字号拉到上限，正文跟着重排（行数变多），面板不关
    #[gpui::test]
    fn dragging_the_slider_changes_the_font_size(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(420.)));
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let first_row_bytes = cx.read(|app| {
            let view = handle.read(app).expect("root is gone").reading.read(app);
            let rows = view.row_bytes();
            rows.get(1).copied().unwrap_or(0)
        });
        assert_eq!(font_size_of(&cx, handle), FONT_SIZE_DEFAULT, "默认字号不对");

        let target = center_of(&mut cx, "zone-center");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "reader-font");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let slider = cx.debug_bounds("font-slider").expect("滑杆没画出来");
        let far_right = gpui::point(
            slider.origin.x + slider.size.width - px(2.),
            slider.origin.y + slider.size.height / 2.,
        );
        cx.simulate_click(far_right, Modifiers::none());
        cx.run_until_parked();

        assert_eq!(font_size_of(&cx, handle), 28., "拖到最右应该是最大字号");
        // 一行能装的字节变少，就说明整章按新字号重排了
        let row_bytes = cx.read(|app| {
            let view = handle.read(app).expect("root is gone").reading.read(app);
            view.row_bytes().to_vec()
        });
        assert!(
            row_bytes.len() > 1 && row_bytes[1] < first_row_bytes,
            "字号变大后每行该变短（重排没发生）：首行 {first_row_bytes} -> {}",
            row_bytes.get(1).copied().unwrap_or(0)
        );
        assert!(
            cx.debug_bounds("font-picker").is_some(),
            "调字号时面板不该自动关"
        );
    }

    // 改字号要保住"正在读的那一行"：锚点是窗口顶部行首，重排后顶部字节不能变
    #[gpui::test]
    fn changing_the_font_keeps_the_top_line(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
        let (book, chapter) = longest_chapter(&cx, handle);
        jump_to_chapter(&mut cx, handle, book, chapter);

        // 先翻两屏，让顶部字节离开章首，否则"保位"和"回章首"分不出来
        for _ in 0..2 {
            let right = center_of(&mut cx, "zone-right");
            cx.simulate_click(right, Modifiers::none());
            cx.run_until_parked();
        }
        let top_before = view_pos(&cx, handle).3;
        assert!(top_before > 0, "没翻走，测不出保位");

        let target = center_of(&mut cx, "zone-center");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "reader-font");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let slider = cx.debug_bounds("font-slider").expect("滑杆没画出来");
        cx.simulate_click(
            gpui::point(
                slider.origin.x + slider.size.width - px(2.),
                slider.origin.y + slider.size.height / 2.,
            ),
            Modifiers::none(),
        );
        cx.run_until_parked();

        assert_eq!(font_size_of(&cx, handle), 28., "字号没改成");
        let (start, _, _, top) = view_pos(&cx, handle);
        // 新字号下整页起点只能落在行首，所以要求"老的首行仍在这一页的第一行里"
        let next_top = cx.read(|app| {
            let view = handle.read(app).expect("root is gone").reading.read(app);
            view.row_bytes().get(start + 1).copied().unwrap_or(u32::MAX)
        });
        assert!(
            top <= top_before && top_before < next_top,
            "改字号后那一行被挤出了页面：{top_before} 不在 [{top}, {next_top})"
        );
        assert!(start > 0, "改字号后行号被归零了，等于回到章首");
    }

    // 拖动过程里不重排：只在停手（120ms）之后才提交，否则每一像素都重排一次整章
    #[gpui::test]
    fn font_size_is_throttled_while_dragging(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let target = center_of(&mut cx, "zone-center");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "reader-font");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let slider = cx.debug_bounds("font-slider").expect("滑杆没画出来");
        let start = gpui::point(
            slider.origin.x + px(4.),
            slider.origin.y + slider.size.height / 2.,
        );
        let far_right = gpui::point(
            slider.origin.x + slider.size.width - px(2.),
            slider.origin.y + slider.size.height / 2.,
        );

        // 按住并拖到最右，但不松手：这时正文还不该重排
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(far_right, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            font_size_of(&cx, handle),
            FONT_SIZE_DEFAULT,
            "拖动过程中就重排了（节流没生效）"
        );

        // 停手 120ms 之后才提交
        cx.executor().advance_clock(Duration::from_millis(
            feature::font_size_picker::COMMIT_DELAY_MS + 40,
        ));
        cx.run_until_parked();
        assert_eq!(font_size_of(&cx, handle), 28., "停手后没提交字号");
    }

    // 窗口缩放不经过任何状态变更：必须靠 bounds 观察者把行表作废、以顶部行首重排
    #[gpui::test]
    fn resizing_the_window_reflows_and_keeps_the_top_line(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(420.)));
        let (book, chapter) = longest_chapter(&cx, handle);
        jump_to_chapter(&mut cx, handle, book, chapter);

        // 先翻一屏，让顶部离开章首
        let right = center_of(&mut cx, "zone-right");
        cx.simulate_click(right, Modifiers::none());
        cx.run_until_parked();
        let (_, total_before, _, top_before) = view_pos(&cx, handle);
        let clip_before = cx
            .debug_bounds("reading-clip")
            .expect("页边界没画")
            .size
            .height;
        assert!(top_before > 0, "没翻走，测不出保位");

        // 缩窄变矮：行宽和每屏行数都该跟着变
        cx.simulate_resize(size(px(900.), px(300.)));
        cx.run_until_parked();

        let clip_after = cx
            .debug_bounds("reading-clip")
            .expect("页边界没画")
            .size
            .height;
        assert!(
            clip_after < clip_before,
            "窗口变矮后页边界没跟着缩：{clip_before} -> {clip_after}"
        );
        let (start_after, total_after, step_after, top_after) = view_pos(&cx, handle);
        assert_ne!(
            (total_after, step_after),
            (total_before, 0),
            "行表没按新宽度重排"
        );
        // 顶部仍是"那一行"：新行表里包含旧顶部字节的那一行
        let next_top = cx.read(|app| {
            let view = handle.read(app).expect("root is gone").reading.read(app);
            view.row_bytes()
                .get(start_after + 1)
                .copied()
                .unwrap_or(u32::MAX)
        });
        assert!(
            top_after <= top_before && top_before < next_top,
            "缩放后那一行被挤掉了：{top_before} 不在 [{top_after}, {next_top})"
        );
    }

    // 胶囊开着时翻页，进度必须实时跟着走（gpui 没有数据绑定，得显式推）
    #[gpui::test]
    fn the_progress_pill_follows_page_turns(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(300.)));
        let (book, chapter) = longest_chapter(&cx, handle);
        jump_to_chapter(&mut cx, handle, book, chapter);

        let center = center_of(&mut cx, "zone-center");
        cx.simulate_click(center, Modifiers::none());
        cx.run_until_parked();
        let before = bar_percent(&cx, handle);

        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        let after = bar_percent(&cx, handle);
        assert!(after > before, "翻页后胶囊的进度没变：{before} -> {after}");
        assert!(
            cx.debug_bounds("reader-bar-progress").is_some(),
            "胶囊被关掉了"
        );
    }

    fn bar_percent(cx: &VisualTestContext, handle: WindowHandle<Root>) -> f32 {
        cx.read(|app| {
            let root = handle.read(app).expect("root is gone");
            let bar = root.reader_bar.entity().expect("capsule is not open");
            bar.read(app).percent()
        })
    }
}
