use std::time::Duration;

use gpui::{
    App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Window, div, prelude::*, px,
};

use crate::assets::FONT_FAMILY;
use crate::theme::{self, tokens};
use crate::ui::motion::{self, Phase, Slide};
use crate::ui::overlay::OverlayView;
use crate::ui::panel;

use super::reading::{FONT_SIZE_MAX, FONT_SIZE_MIN};

// 拖动时的节流：每像素都重排整章会把拖动变成幻灯片，松手则立即提交
pub const COMMIT_DELAY_MS: u64 = 120;

const PANEL_W: f32 = 400.;
const PANEL_PAD: f32 = 20.;
const VALUE_W: f32 = 56.;
const GAP: f32 = 18.;
const TRACK_W: f32 = PANEL_W - 2. * PANEL_PAD - VALUE_W - GAP;
const TRACK_H: f32 = 24.;
const KNOB: f32 = 14.;
// 面板与胶囊的高度差：字号面板要落在胶囊上方，不能叠在一起
const BAR_CLEARANCE: f32 = 62.;

pub enum FontSizeEvent {
    Set(f32),
}

// 字号面板：左滑杆右数值。滑杆的值域就是阅读页的字号档位，
// 面板只负责"报一个整数"，真正会不会重排由 Root 决定
pub struct FontSizePicker {
    size: f32,
    focus: FocusHandle,
    closing: bool,
    // 节流：先记待提交值，120ms 后提交一次；松手立即提交
    pending: Option<f32>,
    generation: u64,
    // 轨道左端的窗口坐标。指针给的是窗口坐标，要减掉它才知道拖到哪了
    track_left: std::rc::Rc<std::cell::Cell<f32>>,
}

impl EventEmitter<FontSizeEvent> for FontSizePicker {}
impl EventEmitter<DismissEvent> for FontSizePicker {}

impl Focusable for FontSizePicker {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FontSizePicker {
    pub fn new(size: f32, cx: &mut Context<Self>) -> Self {
        Self {
            size,
            focus: cx.focus_handle(),
            closing: false,
            pending: None,
            generation: 0,
            track_left: Default::default(),
        }
    }

    #[cfg(test)]
    pub fn size(&self) -> f32 {
        self.size
    }

    // 指针位置 → 字号。夹在档位端点内再取整
    fn size_at(&self, x: f32) -> f32 {
        let left = self.track_left.get();
        let ratio = ((x - left) / TRACK_W).clamp(0., 1.);
        (FONT_SIZE_MIN + ratio * (FONT_SIZE_MAX - FONT_SIZE_MIN)).round()
    }

    fn request(&mut self, size: f32, cx: &mut Context<Self>) {
        if (size - self.size).abs() < f32::EPSILON {
            return;
        }
        self.size = size;
        self.pending = Some(size);
        self.generation += 1;
        let generation = self.generation;
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(COMMIT_DELAY_MS))
                .await;
            this.update(cx, |this, cx| {
                // 期间又拖过：这次定时器作废，让最后一次来提交
                if this.generation != generation {
                    return;
                }
                if let Some(size) = this.pending.take() {
                    cx.emit(FontSizeEvent::Set(size));
                }
            })
            .ok();
        })
        .detach();
    }

    // 松手立刻提交，不等节流窗口
    fn commit_now(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        if let Some(size) = self.pending.take() {
            cx.emit(FontSizeEvent::Set(size));
        }
    }
}

impl OverlayView for FontSizePicker {
    const CLOSE_MS: u64 = 140;

    fn begin_close(&mut self, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        cx.emit(FontSizeEvent::Set(self.size));
        cx.notify();
    }

    fn is_closing(&self) -> bool {
        self.closing
    }
}

impl Render for FontSizePicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();
        let phase = if self.closing {
            Phase::Closing
        } else {
            Phase::Opening
        };
        let anim = motion::animation::<Self>(phase);
        let knob_x = (self.size - FONT_SIZE_MIN) / (FONT_SIZE_MAX - FONT_SIZE_MIN) * TRACK_W;
        let track_left = self.track_left.clone();
        let interactive = !self.closing;

        let track = div()
            .id("font-slider")
            .debug_selector(|| "font-slider".into())
            .occlude()
            .relative()
            .h(px(TRACK_H))
            .w(px(TRACK_W))
            .flex_none()
            .cursor_pointer()
            .child(
                div()
                    .absolute()
                    .top(px((TRACK_H - 4.) / 2.))
                    .left_0()
                    .h(px(4.))
                    .w_full()
                    .rounded(px(2.))
                    .bg(theme.text_muted.opacity(0.28)),
            )
            .child(
                div()
                    .absolute()
                    .top(px((TRACK_H - 4.) / 2.))
                    .left_0()
                    .h(px(4.))
                    .w(px(knob_x))
                    .rounded(px(2.))
                    .bg(theme.accent),
            )
            .child(
                div()
                    .absolute()
                    .top(px((TRACK_H - KNOB) / 2.))
                    .left(px(knob_x - KNOB / 2.))
                    .size(px(KNOB))
                    .rounded(px(KNOB / 2.))
                    .bg(theme.accent),
            );

        let track = if interactive {
            track
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                        let size = this.size_at(f32::from(ev.position.x));
                        this.request(size, cx);
                    }),
                )
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                    if ev.pressed_button == Some(gpui::MouseButton::Left) {
                        let size = this.size_at(f32::from(ev.position.x));
                        this.request(size, cx);
                    }
                }))
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _ev: &MouseUpEvent, _window, cx| {
                        this.commit_now(cx);
                    }),
                )
        } else {
            track
        };

        let panel = panel::floating_panel("font-picker", &self.focus, cx)
            .w(px(PANEL_W))
            .p(px(PANEL_PAD))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(GAP))
            .font_family(FONT_FAMILY)
            // 量轨道的左端：指针给的是窗口坐标，不减去它就算不出拖到哪了。
            // on_children_prepainted 只在裸 Div 上有，所以轨道外面再包一层
            .child(
                div()
                    .flex_none()
                    .h(px(TRACK_H))
                    .w(px(TRACK_W))
                    .on_children_prepainted(move |bounds, _window, _cx| {
                        if let Some(bounds) = bounds.first() {
                            track_left.set(f32::from(bounds.origin.x));
                        }
                    })
                    .child(track),
            )
            .child(
                div()
                    .debug_selector(|| "font-value".into())
                    .w(px(VALUE_W))
                    .text_center()
                    .text_lg()
                    .text_color(theme.text)
                    .child(format!("{:.0}", self.size)),
            );

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(motion::fade(
                panel::scrim("font-picker-clear", interactive, cx),
                "font-picker-fade",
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
                        "font-picker-slide",
                        anim,
                        phase,
                        Slide::Up,
                        tokens::S7,
                    )),
            )
    }
}
