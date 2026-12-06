// wasm 下入口是 wasm_bindgen(start)，不是 fn main
#![cfg_attr(target_family = "wasm", no_main)]

mod assets;
mod chrome;
mod feature;
mod route;
mod theme;

use assets::Assets;
use gpui::{App, Context, Entity, Subscription, Window, div, prelude::*, px};
use gpui_platform::application;

use assets::FONT_FAMILY;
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

        // 返回条只在能回退时出现：书库是栈底，不该顶着一条空工具条
        if self.can_go_back() {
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

            content = content.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .px(px(tokens::S8))
                    .pt(px(tokens::S5))
                    .child(back),
            );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(FONT_FAMILY)
            // 标题栏在 Windows / macOS 上是自绘的，在 Web 上是 0 高度
            .child(chrome::titlebar(window))
            .child(content.child(body))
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
        let handle = cx.open_window(size(px(1280.), px(720.)), |_window, cx| Root::new(cx));
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();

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
}
