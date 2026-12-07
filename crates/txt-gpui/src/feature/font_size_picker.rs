use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Window, div, prelude::*, px,
};

use crate::assets::FONT_FAMILY;
use crate::feature::reading::{FONT_SIZE_MAX, FONT_SIZE_MIN};
use crate::theme::{self, tokens};
use crate::ui::overlay::OverlayView;

const OPEN_MS: u64 = 180;
// 面板落在原来的胶囊位置上方，别和内容抢正中
const BAR_CLEARANCE: f32 = 62.;

// 拖动节流：停下这么久才真正重排，否则每一像素都重排一次整章
pub const COMMIT_DELAY_MS: u64 = 120;

// 面板尺寸写死，是为了能把"鼠标 x → 字号"换算成纯算术：
// 面板在内容区水平居中，轨道左边界 = (内容宽 - 面板宽) / 2 + 内边距
const PANEL_W: f32 = 400.;
const PANEL_PAD: f32 = 20.;
const VALUE_W: f32 = 56.;
const GAP: f32 = 18.;
const TRACK_W: f32 = PANEL_W - 2. * PANEL_PAD - VALUE_W - GAP;
const TRACK_H: f32 = 24.;
const KNOB: f32 = 14.;

pub enum FontSizeEvent {
    Set(f32),
}

// 字号面板：左边一条可拖的滑杆，右边是当前字号。
// 拖动只改数字与滑块位置，**不立刻重排正文**——节流到停手或松开才发出去
pub struct FontSizePicker {
    size: f32,
    // 待提交的字号：拖动中先攒着，到点或松手才 emit
    pending: Option<f32>,
    // 每次拖动都换一个代号，旧的计时器到点发现代号变了就作废
    generation: u64,
    // 轨道左边界（窗口坐标）与宽度，渲染时按当前内容宽度算好
    track_left: f32,
    focus: FocusHandle,
    closing: bool,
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
            size: size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX),
            pending: None,
            generation: 0,
            track_left: 0.,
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

    fn ratio(&self) -> f32 {
        let span = FONT_SIZE_MAX - FONT_SIZE_MIN;
        if span <= 0. {
            0.
        } else {
            ((self.size - FONT_SIZE_MIN) / span).clamp(0., 1.)
        }
    }

    // 鼠标 x 落在轨道的哪一格。拖到轨道外面就贴边，不追出去
    fn size_at(&mut self, x: f32, cx: &mut Context<Self>) {
        let ratio = ((x - self.track_left) / TRACK_W).clamp(0., 1.);
        let raw = FONT_SIZE_MIN + ratio * (FONT_SIZE_MAX - FONT_SIZE_MIN);
        // 整数档位：0.5 的手感太黏，每格 1px 已经够细
        let next = raw.round().clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
        if (next - self.size).abs() < f32::EPSILON {
            return;
        }
        // 只更新显示；真正重排等 tick / 松手
        self.size = next;
        self.pending = Some(next);
        self.schedule_commit(cx);
        cx.notify();
    }

    // 拖动中不断重置计时器：只有"停手 120ms"才提交。代数比对让旧计时器自动作废
    fn schedule_commit(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(COMMIT_DELAY_MS))
                .await;
            this.update(cx, |this, cx| {
                if this.generation == generation {
                    this.commit(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    fn is_closing(&self) -> bool {
        self.closing
    }
}

impl Render for FontSizePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::shell();
        let (anim, reversed) = self.animation();
        let anim_id = if reversed {
            "font-picker-out"
        } else {
            "font-picker-in"
        };
        let progress = move |delta: f32| if reversed { 1. - delta } else { delta };
        let panel_progress = progress;
        let clear_progress = progress;
        let interactive = !self.closing;

        // 轨道几何按当前内容宽度先算好，事件回调里直接读，不再回调里猜布局
        let content_w = f32::from(window.viewport_size().width);
        self.track_left = (content_w - PANEL_W) / 2. + PANEL_PAD;
        let ratio = self.ratio();

        let mut clear = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .debug_selector(|| "font-picker-clear".into());
        if interactive {
            // 与胶囊、纸样同一条约定：退场时不 occlude，把点击让给下面的东西
            clear = clear.occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _window, cx| cx.emit(DismissEvent)),
            );
        }

        let track = div()
            .id("font-slider")
            .debug_selector(|| "font-slider".into())
            .w(px(TRACK_W))
            .h(px(TRACK_H))
            .relative()
            .flex()
            .items_center()
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(theme.text_muted.opacity(0.3)),
            )
            .child(
                // 已选部分：一眼看出"现在到哪了"
                div()
                    .absolute()
                    .left_0()
                    .h(px(4.))
                    .w(px(TRACK_W * ratio))
                    .rounded(px(2.))
                    .bg(theme.accent),
            )
            .child(
                div()
                    .absolute()
                    .left(px((TRACK_W - KNOB) * ratio))
                    .w(px(KNOB))
                    .h(px(KNOB))
                    .rounded(px(KNOB / 2.))
                    .bg(theme.text),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                    this.size_at(f32::from(ev.position.x), cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                // 只在按住左键时跟随：单纯划过不该改字号
                if ev.pressed_button == Some(MouseButton::Left) {
                    this.size_at(f32::from(ev.position.x), cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev, _window, cx| {
                    // 松手立刻提交，不等节流
                    this.commit(cx);
                }),
            );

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
                            .id("font-picker")
                            .debug_selector(|| "font-picker".into())
                            .occlude()
                            .w(px(PANEL_W))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(GAP))
                            .p(px(PANEL_PAD))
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
                            .child(track)
                            .child(
                                div()
                                    .w(px(VALUE_W))
                                    .flex_none()
                                    .text_right()
                                    .text_lg()
                                    .text_color(theme.text)
                                    .debug_selector(|| "font-value".into())
                                    .child(format!("{:.0}", self.size)),
                            )
                            .with_animation(anim_id, anim, move |el, delta| {
                                let t = panel_progress(delta);
                                el.opacity(t).mb(px(-12. * (1. - t)))
                            }),
                    ),
            )
            .font_family(FONT_FAMILY)
    }
}
