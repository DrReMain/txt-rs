use super::metrics::{THUMB_MIN, TRACK_INSET};

// 滚动条的几何：轨道多长、滑块多高、最多能滚多远。
// 全部由"内容高 / 视口高 / 滚动区高"三个数算出来，与视图无关
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Geometry {
    track_h: f32,
    thumb_h: f32,
    max_scroll: f32,
}

impl Geometry {
    pub fn compute(content_h: f32, viewport_h: f32, strip_h: f32) -> Self {
        let track_h = (strip_h - 2. * TRACK_INSET).max(1.);
        let max_scroll = (content_h - viewport_h).max(0.);
        let thumb_h = if content_h <= viewport_h {
            track_h
        } else {
            (track_h * viewport_h / content_h).clamp(THUMB_MIN.min(track_h), track_h)
        };

        Self {
            track_h,
            thumb_h,
            max_scroll,
        }
    }

    // 第一帧还没量到真实高度时用的估值
    pub fn estimate(content_h: f32, viewport_h: f32, window_h: f32) -> Self {
        Self::compute(content_h, viewport_h, window_h)
    }

    pub fn track_h(&self) -> f32 {
        self.track_h
    }

    pub fn thumb_h(&self) -> f32 {
        self.thumb_h
    }

    pub fn max_scroll(&self) -> f32 {
        self.max_scroll
    }

    // 滑块能走的行程：轨道减去滑块自身的高度
    pub fn span(&self) -> f32 {
        (self.track_h - self.thumb_h).max(1.)
    }

    // 内容装得下时不做滚动。界面据此把滑块画成"不可拖"的样子，
    // 否则一条铺满轨道的滑块看起来像卡住了
    pub fn fits(&self) -> bool {
        self.max_scroll <= 0.
    }

    pub fn thumb_top(&self, scroll: f32) -> f32 {
        if self.fits() {
            0.
        } else {
            self.span() * (scroll / self.max_scroll)
        }
    }

    pub fn scroll_for_thumb_top(&self, top: f32) -> f32 {
        if self.fits() {
            0.
        } else {
            (top / self.span()).clamp(0., 1.) * self.max_scroll
        }
    }

    // 指针落在轨道的哪个位置 → 滑块中心对过去
    pub fn scroll_for_pointer(&self, y: f32, track_top: f32) -> f32 {
        if self.fits() {
            return 0.;
        }
        let top = y - track_top - self.thumb_h / 2.;
        self.scroll_for_thumb_top(top)
    }
}

// 滑块的滚动状态与拖拽手势。
//
// 手势只记"指针相对滑块顶部的距离"：挂在滑块上就会拖快一点指针离开滑块、
// 事件不再进来，手势当场断掉。真正的事件绑定放在整页上
#[derive(Default)]
pub struct Scrollbar {
    scroll: f32,
    drag: Option<f32>,
}

impl Scrollbar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    #[cfg(test)]
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    // 窗口变矮或书变少之后，原来的位置可能已经越界
    pub fn sync(&mut self, geo: &Geometry) {
        self.scroll = self.scroll.clamp(0., geo.max_scroll());
        if geo.fits() {
            self.drag = None;
        }
    }

    pub fn scroll_to(&mut self, offset: f32, geo: &Geometry) -> bool {
        let next = offset.clamp(0., geo.max_scroll());
        if (next - self.scroll).abs() > 0.01 {
            self.scroll = next;
            true
        } else {
            false
        }
    }

    pub fn wheel(&mut self, delta_y: f32, geo: &Geometry) -> bool {
        self.scroll_to(self.scroll - delta_y, geo)
    }

    // 起手：点在滑块上就按原来的位置抓，点在轨道空白处先把滑块中心移过去
    pub fn grab(&mut self, y: f32, track_top: f32, geo: &Geometry) -> bool {
        if geo.fits() {
            self.drag = None;
            return false;
        }

        let top = track_top + geo.thumb_top(self.scroll);
        if y >= top && y <= top + geo.thumb_h() {
            self.drag = Some(y - top);
            false
        } else {
            let moved = self.scroll_to(geo.scroll_for_pointer(y, track_top), geo);
            self.drag = Some(geo.thumb_h() / 2.);
            moved
        }
    }

    // 拖动中：1:1 跟手
    pub fn drag_to(&mut self, y: f32, track_top: f32, geo: &Geometry) -> bool {
        let Some(offset) = self.drag else {
            return false;
        };
        let top = y - track_top - offset;
        self.scroll_to(geo.scroll_for_thumb_top(top), geo)
    }

    pub fn release(&mut self) {
        self.drag = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geo(content: f32, viewport: f32, strip: f32) -> Geometry {
        Geometry::compute(content, viewport, strip)
    }

    #[test]
    fn nothing_to_scroll_when_content_fits() {
        let geometry = geo(300., 600., 648.);

        assert!(geometry.fits());
        assert_eq!(geometry.max_scroll(), 0.);
        assert_eq!(geometry.thumb_h(), geometry.track_h());
        assert_eq!(geometry.thumb_top(0.), 0.);
    }

    #[test]
    fn thumb_shrinks_with_the_content_but_keeps_a_handle() {
        let short = geo(900., 600., 648.);
        let long = geo(9000., 600., 648.);

        assert!(short.thumb_h() > long.thumb_h());
        assert!(long.thumb_h() >= THUMB_MIN.min(long.track_h()));
        assert!(long.thumb_h() <= long.track_h());
    }

    #[test]
    fn thumb_top_tracks_scroll_one_to_one() {
        let geometry = geo(1800., 600., 648.);
        let span = geometry.span();

        assert_eq!(geometry.thumb_top(0.), 0.);
        assert!((geometry.thumb_top(geometry.max_scroll()) - span).abs() < 0.001);
        assert!((geometry.thumb_top(geometry.max_scroll() / 2.) - span / 2.).abs() < 0.001);
    }

    #[test]
    fn scroll_round_trips_through_thumb_position() {
        let geometry = geo(1800., 600., 648.);

        for scroll in [0., 200., 700., 1200.] {
            let top = geometry.thumb_top(scroll);
            let back = geometry.scroll_for_thumb_top(top);
            assert!((back - scroll).abs() < 0.01, "{scroll} → {top} → {back}");
        }
    }

    #[test]
    fn grabbing_the_thumb_keeps_the_pointer_offset() {
        let geometry = geo(1800., 600., 648.);
        let mut bar = Scrollbar::new();
        bar.scroll_to(600., &geometry);
        let track_top = 100.;
        let thumb_top = track_top + geometry.thumb_top(600.);

        // 按在滑块正中间：不跳
        bar.grab(thumb_top + geometry.thumb_h() / 2., track_top, &geometry);
        assert_eq!(bar.scroll(), 600.);
        assert!(bar.dragging());
    }

    #[test]
    fn grabbing_the_empty_track_jumps_first() {
        let geometry = geo(1800., 600., 648.);
        let mut bar = Scrollbar::new();

        bar.grab(100. + 500., 100., &geometry);

        assert!(bar.dragging());
        assert!(bar.scroll() > geometry.max_scroll() / 2.);
    }

    #[test]
    fn dragging_moves_exactly_as_far_as_the_pointer() {
        let geometry = geo(1800., 600., 648.);
        let mut bar = Scrollbar::new();
        let track_top = 100.;
        let thumb_top = track_top + geometry.thumb_top(0.);

        bar.grab(thumb_top + 2., track_top, &geometry);
        bar.drag_to(thumb_top + 2. + 20., track_top, &geometry);
        let twenty = bar.scroll();
        bar.drag_to(thumb_top + 2. + 40., track_top, &geometry);
        let forty = bar.scroll();

        assert!(
            ((forty - twenty) - twenty).abs() < 0.5,
            "20px 与 40px 的位移不成比例：{twenty} / {forty}"
        );

        bar.release();
        assert!(!bar.dragging());
    }

    #[test]
    fn wheel_scrolls_up_when_delta_is_positive() {
        // 滚轮向下 = 内容向上走 = scroll 变大
        let geometry = geo(1800., 600., 648.);
        let mut bar = Scrollbar::new();
        bar.scroll_to(400., &geometry);

        assert!(bar.wheel(-40., &geometry));
        assert_eq!(bar.scroll(), 440.);
        assert!(bar.wheel(40., &geometry));
        assert_eq!(bar.scroll(), 400.);
    }

    #[test]
    fn superseded_scroll_position_is_clamped() {
        let geometry = geo(900., 600., 648.);
        let mut bar = Scrollbar::new();
        bar.scroll_to(1000., &geometry);
        assert_eq!(bar.scroll(), geometry.max_scroll());

        // 书变少了：原来的位置越界，要收回来
        bar.sync(&geo(100., 600., 648.));
        assert_eq!(bar.scroll(), 0.);
    }
}
