// wasm 下入口是 wasm_bindgen(start)，不是 fn main
#![cfg_attr(target_family = "wasm", no_main)]

mod assets;
mod chrome;
mod feature;
mod route;
mod theme;

use assets::Assets;
use gpui::{
    App, Context, DismissEvent, Entity, Focusable, Subscription, Window, div, prelude::*, px,
};
use gpui_platform::application;
use std::time::Duration;

use assets::FONT_FAMILY;
use feature::directory::{self, DirectoryEvent, DirectoryView};
use feature::reading::ReadingView;
use feature::shelf::{ShelfEvent, ShelfView};
use route::Route;
use theme::tokens;

// 壳：持路由栈和两个子 view，只负责"分发 + 导航"，不负责页面内容
struct Root {
    route: Route,
    // 导航栈：栈顶是当前位置，永远非空
    history: Vec<Route>,
    shelf: Entity<ShelfView>,
    reading: Entity<ReadingView>,
    // Some = 开着，None = 关着。不再另设 is_open，避免两份真相
    directory: Option<Entity<DirectoryView>>,
    directory_subs: Vec<Subscription>,
    // 每次真正提交一次状态变更就 +1
    rev: u64,
    // render 实际消费到的版本号，测试据此判断"这一版有没有被画出来"
    seen_rev: u64,
    // 订阅必须被持有：Subscription 一 drop 就退订，而且不报错
    _subscriptions: Vec<Subscription>,
}

impl Root {
    fn new(cx: &mut Context<Self>) -> Self {
        let shelf = cx.new(ShelfView::new);
        let reading = cx.new(ReadingView::new);

        // 子 view 只发"用户点了哪本书"，导航决策留在这里
        let subscription = cx.subscribe(&shelf, |this, _shelf, event: &ShelfEvent, cx| {
            let ShelfEvent::Open(book) = event;
            this.navigate(
                Route::Reading {
                    book: *book,
                    chapter: 0,
                },
                cx,
            );
        });

        Self {
            route: Route::Shelf,
            history: vec![Route::Shelf],
            shelf,
            reading,
            directory: None,
            directory_subs: Vec::new(),
            rev: 0,
            seen_rev: 0,
            _subscriptions: vec![subscription],
        }
    }

    fn mutate(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self)) {
        f(self);
        self.rev += 1;
        cx.notify();
    }

    fn can_go_back(&self) -> bool {
        self.history.len() > 1
    }

    // 把路由里的参数喂给对应子 view。
    // 子 view 自己 notify，父级这里不需要跟着通知
    fn apply_route_params(&mut self, route: &Route, cx: &mut Context<Self>) {
        if let Route::Reading { book, chapter } = route {
            self.reading
                .update(cx, |view, cx| view.open(*book, *chapter, cx));
        }
    }

    // 唯一导航入口：先喂参数，再提交路由。
    // 反了会有一帧"路由已经是阅读页、子 view 还没拿到书"
    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route == route {
            return;
        }

        self.apply_route_params(&route, cx);
        self.mutate(cx, |root| {
            root.history.push(route.clone());
            root.route = route;
        });
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if !self.can_go_back() {
            return;
        }

        self.mutate(cx, |root| {
            root.history.pop();
            root.route = root.history.last().cloned().expect("history never empties");
        });

        // 返回后同样要把新栈顶的参数重新喂给子 view，否则界面还停在被离开的那一章
        let route = self.route.clone();
        self.apply_route_params(&route, cx);
    }

    fn toggle_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.directory.is_some() {
            self.close_directory(cx);
        } else {
            self.open_directory(window, cx);
        }
    }

    fn open_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Route::Reading { book, chapter } = &self.route else {
            return;
        };

        let view = cx.new(|cx| DirectoryView::new(*book, *chapter, cx));

        let mut subs = Vec::new();
        // 浮层请求关闭
        subs.push(cx.subscribe(&view, |this, _view, _: &DismissEvent, cx| {
            this.close_directory(cx);
        }));
        // 选中章节：走导航，让 back 能回到跳转前
        subs.push(
            cx.subscribe(&view, |this, _view, event: &DirectoryEvent, cx| {
                let DirectoryEvent::Jump(chapter) = event;
                this.jump_to(*chapter, cx);
            }),
        );

        self.directory = Some(view.clone());
        self.directory_subs = subs;

        // track_focus 只是登记"能聚焦"，不主动给焦点；不给焦点，Esc 收不到
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn close_directory(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.directory.clone() else {
            return;
        };
        // 已经在退了，别叠第二个定时器
        if view.read(cx).is_closing() {
            return;
        }

        // 用户系统里关了动效：立即移除。否则会留一层看不见的整屏遮罩继续吃点击
        if cx.reduce_motion() {
            self.remove_directory(cx);
            return;
        }

        view.update(cx, |view, cx| view.begin_close(cx));
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(directory::CLOSE_MS))
                .await;
            this.update(cx, |root, cx| root.finish_close(cx)).ok();
        })
        .detach();
    }

    // 退场动画时间的终点，由上面的定时器调回来
    fn finish_close(&mut self, cx: &mut Context<Self>) {
        let still_closing = self
            .directory
            .as_ref()
            .is_some_and(|view| view.read(cx).is_closing());
        // 动画期间用户又点开了目录，那这个新的不能删
        if !still_closing {
            return;
        }
        self.remove_directory(cx);
    }

    fn remove_directory(&mut self, cx: &mut Context<Self>) {
        self.directory = None;
        self.directory_subs.clear();
        cx.notify();
    }

    fn jump_to(&mut self, chapter: usize, cx: &mut Context<Self>) {
        let Route::Reading { book, .. } = &self.route else {
            return;
        };
        let route = Route::Reading {
            book: *book,
            chapter,
        };
        self.replace(route, cx);
        self.close_directory(cx);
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
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 这一帧画的是哪一版。测试比对它和 rev，能发现"改了状态却没走到这里"
        self.seen_rev = self.rev;

        let theme = theme::shell();
        let hover_bg = theme.surface_raised;
        let hover_fg = theme.text;

        // 两种 view 类型不同，先擦成 AnyElement 再分支
        let body = match &self.route {
            Route::Shelf => self.shelf.clone().into_any_element(),
            Route::Reading { .. } => self.reading.clone().into_any_element(),
        };

        let mut content = div()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            // 底色只给内容区：根节点一铺，Mica / vibrancy 就被整片盖住
            .bg(theme.bg)
            .text_color(theme.text);

        // 工具条：返回（能回退时）+ 目录（阅读页）。两者都没有就不画，避免空条
        let in_reading = matches!(&self.route, Route::Reading { .. });
        let mut bar = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::S4))
            .px(px(tokens::S8))
            .pt(px(tokens::S5));

        let mut has_bar = false;
        if self.can_go_back() {
            has_bar = true;
            let back = div()
                .id("page-back")
                .debug_selector(|| "page-back".into())
                .flex_none()
                .cursor_pointer()
                .px(px(tokens::S6))
                .py(px(tokens::S3))
                .rounded(px(tokens::R_PILL))
                .text_sm()
                .text_color(theme.text_muted)
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .on_click(cx.listener(|this, _ev, _window, cx| this.back(cx)))
                .child("返回");
            bar = bar.child(back);
        }

        if in_reading {
            has_bar = true;
            let directory = div()
                .id("open-directory")
                .debug_selector(|| "open-directory".into())
                .flex_none()
                .cursor_pointer()
                .px(px(tokens::S6))
                .py(px(tokens::S3))
                .rounded(px(tokens::R_PILL))
                .text_sm()
                .text_color(theme.text_muted)
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .on_click(cx.listener(|this, _ev, window, cx| this.toggle_directory(window, cx)))
                .child("目录");
            bar = bar.child(div().flex_1()).child(directory);
        }

        if has_bar {
            content = content.child(bar);
        }

        content = content.child(body);

        // 浮层放最后一个：同层里后画的盖在上面，不需要 z-index
        if let Some(directory) = &self.directory {
            content = content.child(directory.clone());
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
    cx.open_window(options, |_window, cx| cx.new(Root::new))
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

    // 断言"看得见的东西"：点书 → 阅读页且子 view 拿到参数；返回 → 书库且返回条消失
    #[gpui::test]
    fn opening_a_book_navigates_and_passes_params(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);

        assert!(cx.debug_bounds("shelf-page").is_some(), "初始应在书库");
        assert!(
            cx.debug_bounds("page-back").is_none(),
            "书库是栈底，不该有返回条"
        );
        assert_eq!(snapshot(&cx, handle), (Route::Shelf, None, 0, 0));

        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert!(cx.debug_bounds("reading-page").is_some(), "没切到阅读页");
        assert!(cx.debug_bounds("page-back").is_some(), "阅读页应有返回条");
        let (route, book, rev, seen) = snapshot(&cx, handle);
        assert_eq!(
            route,
            Route::Reading {
                book: BookId(1),
                chapter: 0
            }
        );
        assert_eq!(book, Some(BookId(1)), "路由变了，但子 view 没拿到参数");
        assert_eq!((rev, seen), (1, 1), "状态变了，但这一版没被画出来");

        let back = center_of(&mut cx, "page-back");
        cx.simulate_click(back, Modifiers::none());
        cx.run_until_parked();

        assert!(cx.debug_bounds("shelf-page").is_some(), "没返回书库");
        assert!(
            cx.debug_bounds("page-back").is_none(),
            "回到栈底后返回条该消失"
        );
        assert_eq!(snapshot(&cx, handle), (Route::Shelf, Some(BookId(1)), 2, 2));
    }

    // 提交语义不需要窗口：直接建 entity 更干净
    #[gpui::test]
    fn no_op_navigation_does_not_commit(cx: &mut TestAppContext) {
        let root = cx.new(Root::new);

        // 去往当前路由
        cx.update(|app| root.update(app, |root, cx| root.navigate(Route::Shelf, cx)));
        assert_eq!(cx.update(|app| root.read(app).rev), 0, "同路由不该提交");

        // 栈底返回
        cx.update(|app| root.update(app, |root, cx| root.back(cx)));
        assert_eq!(cx.update(|app| root.read(app).rev), 0, "栈底返回不该提交");
        assert_eq!(
            cx.update(|app| root.read(app).history.len()),
            1,
            "历史栈不能为空"
        );

        // 换路由：提交一版，并把参数喂给子 view
        let target = Route::Reading {
            book: BookId(2),
            chapter: 3,
        };
        cx.update(|app| root.update(app, |root, cx| root.navigate(target, cx)));
        assert_eq!(cx.update(|app| root.read(app).rev), 1, "换路由应当提交一版");
        let (book, chapter) = cx.update(|app| {
            let view = root.read(app).reading.read(app);
            (view.book(), view.chapter())
        });
        assert_eq!(book, Some(BookId(2)), "导航后子 view 应拿到书");
        assert_eq!(chapter, 3, "导航后子 view 应拿到章");
    }

    // 关掉动效再开窗：headless 里推不动动画帧，布局会停在起始位置，点不到目标
    fn open_app(cx: &mut TestAppContext) -> (WindowHandle<Root>, VisualTestContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let handle = cx.open_window(size(px(1280.), px(720.)), |_window, cx| Root::new(cx));
        let visual = VisualTestContext::from_window(handle.into(), cx);
        visual.run_until_parked();
        (handle, visual)
    }

    // 打开一本书并弹出目录，供下面几条测试复用
    fn open_reading_and_directory(cx: &mut VisualTestContext) {
        let target = center_of(cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(cx, "open-directory");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
    }

    // 跳章是"就地替换"当前页，不是压栈：返回要回书库，不能回上一章
    #[gpui::test]
    fn jumping_a_chapter_replaces_the_current_entry(cx: &mut TestAppContext) {
        let (handle, mut cx) = open_app(cx);

        open_reading_and_directory(&mut cx);
        assert!(cx.debug_bounds("directory-scrim").is_some(), "目录没打开");

        let target = center_of(&mut cx, "chapter-2");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_none(),
            "选完章该关掉目录"
        );
        let (route, book, rev, seen) = snapshot(&cx, handle);
        assert_eq!(
            route,
            Route::Reading {
                book: BookId(1),
                chapter: 2
            },
            "跳章后路由没变"
        );
        assert_eq!(book, Some(BookId(1)), "跳章后子 view 应拿到书");
        assert_eq!((rev, seen), (2, 2), "跳章这一版没被画出来");

        // 关键断言：历史长度没变，back 直接回书库
        assert_eq!(
            cx.read(|app| handle.read(app).expect("root is gone").history.len()),
            2,
            "跳章不该往历史里压新的一项"
        );
        let target = center_of(&mut cx, "page-back");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let (route, _, _, _) = snapshot(&cx, handle);
        assert_eq!(route, Route::Shelf, "返回应直接回书库，而不是上一章");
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
        assert_eq!(
            snapshot(&cx, handle).0,
            Route::Reading {
                book: BookId(1),
                chapter: 0
            }
        );
    }

    // occlude 生效：点面板里面的空白不该把浮层关掉
    #[gpui::test]
    fn clicking_inside_the_panel_keeps_it_open(cx: &mut TestAppContext) {
        let (_handle, mut cx) = open_app(cx);

        open_reading_and_directory(&mut cx);
        let panel = cx.debug_bounds("directory-panel").expect("panel not drawn");
        let inside = gpui::point(panel.origin.x + px(8.), panel.origin.y + px(8.));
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

    // 退场要真播完才移除。这条不开 reduce_motion，走默认路径
    #[gpui::test]
    fn closing_the_directory_waits_for_the_animation(cx: &mut TestAppContext) {
        let handle = cx.open_window(size(px(1280.), px(720.)), |_window, cx| Root::new(cx));
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();

        // 书卡与"目录"按钮位置固定，不受面板滑入的影响
        let target = center_of(&mut cx, "book-1");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        let target = center_of(&mut cx, "open-directory");
        cx.simulate_click(target, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("directory-scrim").is_some(), "目录没打开");

        // 遮罩是整屏的，位置和滑入动画无关
        let scrim = center_of(&mut cx, "directory-scrim");
        cx.simulate_click(scrim, Modifiers::none());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_some(),
            "点遮罩应先进退场动画，不该立即消失"
        );

        cx.executor()
            .advance_clock(Duration::from_millis(directory::CLOSE_MS + 40));
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("directory-scrim").is_none(),
            "动画时长到了，浮层应该被移除"
        );
        assert!(cx.debug_bounds("reading-page").is_some(), "应仍在阅读页");
    }
}
