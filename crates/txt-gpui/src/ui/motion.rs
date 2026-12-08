use std::time::Duration;

use gpui::{Animation, AnimationExt, IntoElement, Styled, px};

use crate::ui::overlay::OverlayView;

// 浮层的一生只有两个阶段。把"进场/退场"抽成一个枚举，
// 各浮层就不必自己算 reversed、自己取反进度
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Opening,
    Closing,
}

impl Phase {
    pub fn is_closing(self) -> bool {
        matches!(self, Self::Closing)
    }

    // 退场时进度要从 1 往 0 走，进场时从 0 往 1
    pub fn progress(self, delta: f32) -> f32 {
        if self.is_closing() { 1. - delta } else { delta }
    }
}

// 进场慢一点、退场快一点：出现要看清，消失不能拖
pub fn animation<T: OverlayView>(phase: Phase) -> Animation {
    let ms = match phase {
        Phase::Opening => T::OPEN_MS,
        Phase::Closing => T::CLOSE_MS,
    };
    let easing = match phase {
        Phase::Opening => gpui::ease_in_out,
        Phase::Closing => gpui::quadratic,
    };
    Animation::new(Duration::from_millis(ms)).with_easing(easing)
}

// 位移方向。上方浮层从下往上浮，下方浮层从上往下落：
// 方向本身是语义（"从工具条里长出来"），不是数值
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slide {
    Up,
    Down,
    None,
}

// 淡入淡出。所有浮层的遮罩、面板都走这一个函数，避免四处各写一遍进度换算
pub fn fade<E>(el: E, id: &'static str, anim: Animation, phase: Phase) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    el.with_animation(id, anim, move |el, delta| el.opacity(phase.progress(delta)))
}

// 淡入 + 位移。`travel` 是起始位置的偏移量，收尾时归零
pub fn fade_slide<E>(
    el: E,
    id: &'static str,
    anim: Animation,
    phase: Phase,
    slide: Slide,
    travel: f32,
) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    el.with_animation(id, anim, move |el, delta| {
        let t = phase.progress(delta);
        let el = el.opacity(t);
        match slide {
            Slide::Up => el.mb(px(-travel * (1. - t))),
            Slide::Down => el.mt(px(-travel * (1. - t))),
            Slide::None => el,
        }
    })
}
