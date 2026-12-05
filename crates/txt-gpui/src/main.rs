// wasm 下入口是 wasm_bindgen(start)，不是 fn main
#![cfg_attr(target_family = "wasm", no_main)]

mod assets;
mod chrome;
mod theme;

use assets::Assets;
use gpui::{App, Context, Window, div, prelude::*, px};
use gpui_platform::application;

use assets::FONT_FAMILY;
use theme::tokens;

// 两个页面的占位。L05 会把它换成真正的路由栈，现在只要能证明
// "状态变了，界面跟着变" 就够。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Shelf,
    Reading,
}

impl Page {
    fn other(self) -> Self {
        match self {
            Self::Shelf => Self::Reading,
            Self::Reading => Self::Shelf,
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Shelf => "书库",
            Self::Reading => "阅读",
        }
    }

    fn action(self) -> &'static str {
        match self {
            Self::Shelf => "去阅读",
            Self::Reading => "回书库",
        }
    }
}

struct Root {
    page: Page,
    // 每次真正提交一次状态变更就 +1
    rev: u64,
    // render 实际消费到的版本号，测试据此判断"这一版有没有被画出来"
    seen_rev: u64,
}

impl Root {
    fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            page: Page::Shelf,
            rev: 0,
            seen_rev: 0,
        }
    }

    fn mutate(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self)) {
        f(self);
        self.rev += 1;
        cx.notify();
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page == page {
            return;
        }
        self.mutate(cx, |root| root.page = page);
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 这一帧画的是哪一版。测试比对它和 rev，能发现"改了状态却没走到这里"
        self.seen_rev = self.rev;

        let theme = theme::shell();
        let hover_bg = theme.surface_raised;
        let hover_fg = theme.text;
        let page = self.page;

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(FONT_FAMILY)
            // 标题栏在 Windows / macOS 上是自绘的，在 Web 上是 0 高度
            .child(chrome::titlebar(window))
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(tokens::S6))
                    // 底色只给内容区：根节点一铺，Mica / vibrancy 就被整片盖住
                    .bg(theme.bg)
                    .text_color(theme.text)
                    .child(
                        div()
                            .debug_selector(move || {
                                match page {
                                    Page::Shelf => "page-shelf",
                                    Page::Reading => "page-reading",
                                }
                                .into()
                            })
                            .text_3xl()
                            .child(page.heading()),
                    )
                    .child(
                        div()
                            .id("page-switch")
                            .debug_selector(|| "page-switch".into())
                            .cursor_pointer()
                            .px(px(tokens::S7))
                            .py(px(tokens::S3))
                            .rounded(px(tokens::R_PILL))
                            .bg(theme.surface)
                            .text_sm()
                            .text_color(theme.text_muted)
                            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                            // on_click 只给 &mut App，拿不到 Root；
                            // cx.listener 把 WeakEntity 装进闭包，回调时再 update
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                let next = this.page.other();
                                this.go(next, cx);
                            }))
                            .child(page.action()),
                    ),
            )
    }
}

fn load_bundled_fonts(cx: &mut App) {
    cx.text_system()
        .add_fonts(assets::fonts())
        .expect("failed to load bundled fonts");
}

fn open_root(cx: &mut App) {
    load_bundled_fonts(cx);
    // macOS 要在这里注册应用菜单，否则左上角没有应用名、Cmd+Q 无效；
    // 其他平台是空实现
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

    // 取某个 selector 的中心点，没画出来就 panic 并报出是谁
    fn center_of(cx: &mut VisualTestContext, id: &'static str) -> Point<Pixels> {
        cx.debug_bounds(id)
            .unwrap_or_else(|| panic!("{id} was not drawn"))
            .center()
    }

    // (提交的版本, 画出来的版本)。两者相等才说明"改的东西真的上屏了"
    fn revisions(cx: &VisualTestContext, handle: WindowHandle<Root>) -> (u64, u64) {
        cx.read(|app| {
            let root = handle.read(app).expect("root view is gone");
            (root.rev, root.seen_rev)
        })
    }

    // 断言"看得见的东西"：每次点击后，当前页面的 selector 必须出现；
    // 同时版本号必须被 render 消费，否则就是改了状态没上屏。
    #[gpui::test]
    fn clicking_the_switch_moves_between_pages(cx: &mut TestAppContext) {
        let handle = cx.open_window(size(px(1280.), px(720.)), |_window, cx| Root::new(cx));
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();

        assert!(cx.debug_bounds("page-shelf").is_some(), "初始应停在书库");
        assert_eq!(revisions(&cx, handle), (0, 0));

        let switch = center_of(&mut cx, "page-switch");
        cx.simulate_click(switch, Modifiers::none());
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("page-reading").is_some(),
            "点击后没切到阅读页"
        );
        assert_eq!(
            revisions(&cx, handle),
            (1, 1),
            "状态变了，但这一版没被画出来"
        );

        let switch = center_of(&mut cx, "page-switch");
        cx.simulate_click(switch, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("page-shelf").is_some(), "没有切回书库");
        assert_eq!(revisions(&cx, handle), (2, 2));
    }

    // 去往当前所在的页面不该产生新版本：早退必须挡在 mutate 之前，
    // 否则 mutate 会照常 +1 并通知，界面白重绘一次。
    // 这条只关心提交语义，不需要窗口，所以直接建 entity 更干净
    #[gpui::test]
    fn going_to_the_current_page_does_not_commit(cx: &mut TestAppContext) {
        let root = cx.new(Root::new);

        cx.update(|app| {
            root.update(app, |root, cx| {
                let current = root.page;
                root.go(current, cx);
            });
        });
        assert_eq!(cx.update(|app| root.read(app).rev), 0, "同页不该提交新版本");

        cx.update(|app| root.update(app, |root, cx| root.go(Page::Reading, cx)));
        assert_eq!(cx.update(|app| root.read(app).rev), 1, "换页应当提交一版");
    }
}
