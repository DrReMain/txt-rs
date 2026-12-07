use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, Window, div, prelude::*, px,
};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, paper, paper::PaperKind, tokens};
use crate::ui::overlay::OverlayView;

const OPEN_MS: u64 = 180;
// 面板与胶囊的高度差：纸样面板要落在胶囊上方，不能叠在一起
const BAR_CLEARANCE: f32 = 62.;

pub enum PaperEvent {
    Pick(PaperKind),
}

// 纸样选择：三张纸并排，点一下就换
pub struct PaperPicker {
    current: PaperKind,
    focus: FocusHandle,
    closing: bool,
}

impl EventEmitter<PaperEvent> for PaperPicker {}
impl EventEmitter<DismissEvent> for PaperPicker {}

impl Focusable for PaperPicker {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PaperPicker {
    pub fn new(current: PaperKind, cx: &mut Context<Self>) -> Self {
        Self {
            current,
            focus: cx.focus_handle(),
            closing: false,
        }
    }

    fn animation(&self) -> (Animation, bool) {
        if self.closing {
            (
                Animation::new(Duration::from_millis(Self::CLOSE_MS)).with_easing(gpui::quadratic),
                true,
            )
        } else {
            (
                Animation::new(Duration::from_millis(OPEN_MS)).with_easing(gpui::ease_in_out),
                false,
            )
        }
    }
}

impl OverlayView for PaperPicker {
    const CLOSE_MS: u64 = 140;

    fn begin_close(&mut self, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        cx.notify();
    }

    fn is_closing(&self) -> bool {
        self.closing
    }
}

impl Render for PaperPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();
        let (anim, reversed) = self.animation();
        let anim_id = if reversed {
            "paper-picker-out"
        } else {
            "paper-picker-in"
        };
        let progress = move |delta: f32| if reversed { 1. - delta } else { delta };
        let panel_progress = progress;
        let clear_progress = progress;
        let interactive = !self.closing;

        let mut clear = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .debug_selector(|| "paper-picker-clear".into());
        if interactive {
            // 与胶囊同一条约定：退场时不 occlude，把点击让给下面的东西
            clear = clear.occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _window, cx| cx.emit(DismissEvent)),
            );
        }

        // 逐个构造而不是 map：listener 要 &mut cx，闭包里捕获会和外层的借用打架
        let mut swatches = Vec::with_capacity(PaperKind::ALL.len());
        for kind in PaperKind::ALL {
            swatches.push(self.swatch(kind, theme, cx));
        }

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                clear.with_animation(anim_id, anim.clone(), move |el, delta| {
                    el.opacity(clear_progress(delta))
                }),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pb(px(tokens::S9 + BAR_CLEARANCE))
                    .child(
                        div()
                            .id("paper-picker")
                            .debug_selector(|| "paper-picker".into())
                            .occlude()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tokens::S5))
                            .p(px(tokens::S5))
                            .rounded(px(tokens::R_LG))
                            .bg(theme.surface)
                            .border(px(1.))
                            .border_color(theme.border)
                            .shadow(vec![gpui::BoxShadow {
                                color: gpui::rgba(0x000000e6).into(),
                                offset: gpui::point(px(0.), px(8.)),
                                blur_radius: px(28.),
                                spread_radius: px(0.),
                                inset: false,
                            }])
                            .track_focus(&self.focus)
                            .on_key_down(cx.listener(|_this, ev: &KeyDownEvent, _window, cx| {
                                if ev.keystroke.key == "escape" {
                                    cx.emit(DismissEvent);
                                }
                            }))
                            .children(swatches)
                            .with_animation(anim_id, anim, move |el, delta| {
                                let t = panel_progress(delta);
                                el.opacity(t).mb(px(-12. * (1. - t)))
                            }),
                    ),
            )
            .font_family(FONT_FAMILY)
    }
}

impl PaperPicker {
    // 一张纸样：纸底色 + 两行假文字。界面不给纸起名字，认色就行
    fn swatch(
        &self,
        kind: PaperKind,
        theme: &theme::Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let sheet = paper::get(kind);
        let selected = kind == self.current;

        div()
            .id(gpui::ElementId::Name(
                format!("paper-{}", kind.code()).into(),
            ))
            .debug_selector(move || format!("paper-{}", kind.code()))
            .flex()
            .flex_col()
            .items_center()
            .cursor_pointer()
            .on_click(cx.listener(move |_this, _ev, _window, cx| cx.emit(PaperEvent::Pick(kind))))
            .child(
                div()
                    .w(px(84.))
                    .h(px(104.))
                    .relative()
                    .rounded(px(tokens::R_SM))
                    .bg(sheet.bg)
                    .border(px(if selected { 2. } else { 1. }))
                    .border_color(if selected { theme.accent } else { theme.border })
                    // 两行"字"：让纸样看起来像一页，而不是一块色卡
                    .child(
                        div()
                            .absolute()
                            .top(px(18.))
                            .left(px(14.))
                            .right(px(14.))
                            .flex()
                            .flex_col()
                            .gap(px(tokens::S2))
                            .child(
                                div()
                                    .h(px(3.))
                                    .w_full()
                                    .rounded(px(2.))
                                    .bg(sheet.ink_muted.opacity(0.75)),
                            )
                            .child(
                                div()
                                    .h(px(3.))
                                    .w(px(38.))
                                    .rounded(px(2.))
                                    .bg(sheet.ink_faint),
                            ),
                    ),
            )
    }
}
