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

use gpui::{App, Context, DismissEvent, Entity, Focusable, Subscription, Window, div, prelude::*};
use gpui_platform::application;
use txt_core::{LibraryStore, mock::MockLibrary};

use assets::{Assets, FONT_FAMILY};
use feature::directory::{DirectoryEvent, DirectoryView};
use feature::paper_picker::{PaperEvent, PaperPicker};
use feature::reader_bar::{ReaderBar, ReaderBarEvent};
use feature::reading::{ReadingEvent, ReadingView};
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
    directory: OverlaySlot<DirectoryView>,
    paper_picker: OverlaySlot<PaperPicker>,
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

        // 订阅要持有，否则 new 结束就静默失效。用 subscribe_in 是为了回调里能拿到 window
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &shelf,
            window,
            |this, _view, event: &ShelfEvent, _window, cx| {
                let ShelfEvent::Open(book) = event;
                this.navigate(
                    Route::Reading {
                        book: book.clone(),
                        chapter: 1,
                    },
                    cx,
                );
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &reading,
            window,
            |this, _view, event: &ReadingEvent, window, cx| match event {
                ReadingEvent::CenterZone => this.toggle_reader_bar(window, cx),
                ReadingEvent::LeftZone => eprintln!("[reading] 左热区：上一页（待实现）"),
                ReadingEvent::RightZone => eprintln!("[reading] 右热区：下一页（待实现）"),
            },
        ));

        Self {
            route: Route::Shelf,
            history: vec![Route::Shelf],
            store,
            shelf,
            reading,
            paper: paper::default_kind(),
            directory: OverlaySlot::default(),
            paper_picker: OverlaySlot::default(),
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
        if let Route::Reading { book, chapter } = route {
            let (book, number, paper) = (book.clone(), *chapter, self.paper);

            // 正文在这里向数据源要：view 只画别人给它的东西
            let Some(entry) = self.store.chapter(book.clone(), number) else {
                eprintln!("[root] 取不到第 {number} 章");
                return;
            };
            let Some(text) = self.store.text(book.clone()) else {
                return;
            };

            let body = &text[entry.body.start as usize..entry.body.end as usize];
            let paragraphs: Vec<String> = body
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect();

            self.reading.update(cx, |view, cx| {
                view.open(book, entry, paragraphs, cx);
                view.set_paper(paper, cx);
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
        if self.route == route {
            return;
        }

        let params = route.clone();
        self.mutate(cx, move |root| {
            if let Some(top) = root.history.last_mut() {
                *top = route.clone();
            }
            root.route = route;
        });
        self.apply_route_params(&params, cx);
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
        let had =
            self.directory.is_open() || self.paper_picker.is_open() || self.reader_bar.is_open();
        self.directory.clear();
        self.paper_picker.clear();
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

        let view = cx.new(ReaderBar::new);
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
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // 这一帧画的是哪一版。测试比对它和 rev，能发现"改了状态却没走到这里"
        self.seen_rev = self.rev;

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
        if let Some(bar) = self.reader_bar.entity() {
            content = content.child(bar.clone());
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(FONT_FAMILY)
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
        Modifiers, Pixels, Point, TestAppContext, VisualTestContext, WindowHandle, px, size,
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
        cx.update(|cx| cx.set_reduce_motion(true));
        let handle = cx.open_window(size(px(1280.), px(720.)), Root::new);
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

    // 正文栏要收在可读宽度里，不能跟着窗口铺满
    #[gpui::test]
    fn reading_column_stays_readable_on_a_wide_window(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        let column = cx.debug_bounds("reading-column").expect("正文栏没画出来");
        assert!(
            column.size.width <= px(700.),
            "正文栏宽 {} 铺得太开",
            column.size.width
        );
    }
}
