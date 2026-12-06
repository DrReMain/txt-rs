use gpui::{App, Context, DismissEvent, Entity, EventEmitter, Focusable, Render, Subscription};

// 浮层的共同契约。有了它，Root 就能对目录、胶囊用同一套开关与退场流程
pub trait OverlayView: Render + Focusable + EventEmitter<DismissEvent> + Sized + 'static {
    // 退场动画时长。Root 用它安排"什么时候真正移除"
    const CLOSE_MS: u64;

    // 进入退场状态并开始播动画，重复调用无效
    fn begin_close(&mut self, cx: &mut Context<Self>);
    fn is_closing(&self) -> bool;
}

// 一个浮层槽位：要么空着，要么装着一个（可能正在退场的）视图。
// 不设 is_open 之类的布尔，Some/None 就是开关本身
pub struct OverlaySlot<T: OverlayView> {
    view: Option<Entity<T>>,
    subs: Vec<Subscription>,
}

impl<T: OverlayView> Default for OverlaySlot<T> {
    fn default() -> Self {
        Self {
            view: None,
            subs: Vec::new(),
        }
    }
}

impl<T: OverlayView> OverlaySlot<T> {
    pub fn is_open(&self) -> bool {
        self.view.is_some()
    }

    pub fn entity(&self) -> Option<&Entity<T>> {
        self.view.as_ref()
    }

    pub fn put(&mut self, view: Entity<T>, subs: Vec<Subscription>) {
        self.view = Some(view);
        self.subs = subs;
    }

    pub fn clear(&mut self) {
        self.view = None;
        self.subs.clear();
    }

    // 只移除"确实在退场"的那个：迟到的定时器不该删掉用户刚重新打开的新浮层
    pub fn finish(&mut self, cx: &App) -> bool {
        let closing = self
            .view
            .as_ref()
            .is_some_and(|view| view.read(cx).is_closing());
        if closing {
            self.clear();
        }
        closing
    }
}
