use gpui::{
    App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, Render, Subscription,
};

// 浮层的共同契约。四个浮层（目录、纸样、字号、工具条）行为一致：
// 自己播入场动画、被要求关闭时播退场、播完由宿主移除
pub trait OverlayView: Render + Focusable + EventEmitter<DismissEvent> + Sized + 'static {
    // 进场时长。默认 180ms：短于这个看不出位移，长于这个显得迟钝
    const OPEN_MS: u64 = 180;
    // 退场时长。比进场短，消失干脆一点
    const CLOSE_MS: u64;

    // 进入退场状态并开始播动画，重复调用无效
    fn begin_close(&mut self, cx: &mut Context<Self>);
    fn is_closing(&self) -> bool;
}

// 一个浮层槽位：要么空着，要么装着一个（可能正在退场的）视图。
// 不设 is_open 布尔，Some/None 就是开关本身
pub struct Slot<T: OverlayView> {
    view: Option<Entity<T>>,
    // 订阅必须持有：不持有的话视图一建完回调就静默失效
    _subscriptions: Vec<Subscription>,
}

impl<T: OverlayView> Default for Slot<T> {
    fn default() -> Self {
        Self {
            view: None,
            _subscriptions: Vec::new(),
        }
    }
}

impl<T: OverlayView> Slot<T> {
    pub fn is_open(&self) -> bool {
        self.view.is_some()
    }

    pub fn entity(&self) -> Option<&Entity<T>> {
        self.view.as_ref()
    }

    pub fn entity_cloned(&self) -> Option<Entity<T>> {
        self.view.clone()
    }

    pub fn open(&mut self, view: Entity<T>, subscriptions: Vec<Subscription>) {
        self.view = Some(view);
        self._subscriptions = subscriptions;
    }

    pub fn clear(&mut self) {
        self.view = None;
        self._subscriptions.clear();
    }

    // 已经在退场就别再叫一次：叠第二个定时器会让移除时机乱掉
    pub fn begin_close(&mut self, cx: &mut App) -> bool {
        let Some(view) = self.view.clone() else {
            return false;
        };
        if view.read(cx).is_closing() {
            return false;
        }
        view.update(cx, |view, cx| view.begin_close(cx));
        true
    }

    // 只移除"确实在退场"的那个：迟到的定时器不该删掉用户刚重新打开的新浮层
    pub fn finish_if_closing(&mut self, cx: &App) -> bool {
        let closing = self
            .view
            .as_ref()
            .is_some_and(|view| view.read(cx).is_closing());
        if closing {
            self.clear();
        }
        closing
    }

    pub fn focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        self.view
            .as_ref()
            .map(|view| view.read(cx).focus_handle(cx))
    }
}
