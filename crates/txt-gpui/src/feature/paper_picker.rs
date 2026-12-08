use gpui::{
    App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*, px,
};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, paper, paper::PaperKind, tokens};
use crate::ui::motion::{self, Phase, Slide};
use crate::ui::overlay::OverlayView;
use crate::ui::panel;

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
        let phase = if self.closing {
            Phase::Closing
        } else {
            Phase::Opening
        };
        let anim = motion::animation::<Self>(phase);
        let interactive = !self.closing;

        // 逐个构造而不是 map：listener 要 &mut cx，闭包里捕获会和外层的借用打架
        let mut swatches = Vec::with_capacity(PaperKind::ALL.len());
        for kind in PaperKind::ALL {
            swatches.push(self.swatch(kind, theme, cx));
        }

        let panel = panel::floating_panel("paper-picker", &self.focus, cx)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(tokens::S5))
            .p(px(tokens::S5))
            .font_family(FONT_FAMILY)
            .children(swatches);

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(motion::fade(
                panel::scrim("paper-picker-clear", interactive, cx),
                "paper-picker-fade",
                anim.clone(),
                phase,
            ))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pb(px(tokens::S9 + BAR_CLEARANCE))
                    .child(motion::fade_slide(
                        panel,
                        "paper-picker-slide",
                        anim,
                        phase,
                        Slide::Up,
                        tokens::S7,
                    )),
            )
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
