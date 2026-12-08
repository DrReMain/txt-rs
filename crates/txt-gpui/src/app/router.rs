pub use txt_core::BookId;

// 一个"位置"：界面上停在哪，由它唯一决定。
// 参数必须放在这里——一旦有了 history，参数放在别处就会和位置脱钩
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Route {
    Shelf,
    Reading { book: BookId, chapter: u32 },
}

// 路由栈。只做"现在是哪、从哪来"，不碰视图、不碰数据
#[derive(Debug)]
pub struct Router {
    current: Route,
    // 栈底永远是书库，所以长度 1 就等于"回不去了"
    history: Vec<Route>,
}

impl Default for Router {
    fn default() -> Self {
        Self::new()
    }
}

impl Router {
    pub fn new() -> Self {
        Self {
            current: Route::Shelf,
            history: vec![Route::Shelf],
        }
    }

    pub fn current(&self) -> &Route {
        &self.current
    }

    pub fn depth(&self) -> usize {
        self.history.len()
    }

    pub fn can_go_back(&self) -> bool {
        self.history.len() > 1
    }

    pub fn is_reading(&self) -> bool {
        matches!(self.current, Route::Reading { .. })
    }

    // 当前位置若是阅读页，给出书号与章号
    pub fn place(&self) -> Option<(BookId, u32)> {
        match &self.current {
            Route::Reading { book, chapter } => Some((book.clone(), *chapter)),
            Route::Shelf => None,
        }
    }

    // 开一页新的。同一个位置不重复入栈，返回是否真的动了
    pub fn push(&mut self, route: Route) -> bool {
        if self.current == route {
            return false;
        }
        self.history.push(route.clone());
        self.current = route;
        true
    }

    // 就地替换栈顶。跳章不是"又开了一页"，返回仍应回到书库而不是上一章
    pub fn replace(&mut self, route: Route) -> bool {
        if self.current == route {
            return false;
        }
        if let Some(top) = self.history.last_mut() {
            *top = route.clone();
        }
        self.current = route;
        true
    }

    // 返回上一页。栈底是书库，不会空
    pub fn back(&mut self) -> Option<Route> {
        if !self.can_go_back() {
            return None;
        }
        self.history.pop();
        let route = self.history.last().cloned().expect("栈底永远是书库");
        self.current = route.clone();
        Some(route)
    }

    #[cfg(test)]
    pub fn history(&self) -> &[Route] {
        &self.history
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(chapter: u32) -> Route {
        Route::Reading {
            book: BookId::derive(7, 9),
            chapter,
        }
    }

    #[test]
    fn starts_at_the_shelf_with_nothing_to_go_back_to() {
        let router = Router::new();

        assert_eq!(*router.current(), Route::Shelf);
        assert!(!router.can_go_back());
        assert_eq!(router.place(), None);
    }

    #[test]
    fn opening_a_book_pushes_a_frame() {
        let mut router = Router::new();

        assert!(router.push(reading(1)));
        assert_eq!(router.depth(), 2);
        assert!(router.can_go_back());
        assert_eq!(router.place().map(|(_, chapter)| chapter), Some(1));
    }

    #[test]
    fn the_same_place_is_not_pushed_twice() {
        let mut router = Router::new();
        router.push(reading(1));

        assert!(!router.push(reading(1)));
        assert_eq!(router.depth(), 2);
    }

    // 跳章只换栈顶：返回仍回书库
    #[test]
    fn replacing_keeps_the_stack_depth() {
        let mut router = Router::new();
        router.push(reading(1));

        assert!(router.replace(reading(5)));
        assert_eq!(router.depth(), 2);
        assert_eq!(router.place().map(|(_, chapter)| chapter), Some(5));
        assert_eq!(router.back(), Some(Route::Shelf));
    }

    #[test]
    fn back_walks_the_stack_and_stops_at_the_shelf() {
        let mut router = Router::new();
        router.push(reading(1));

        assert_eq!(router.back(), Some(Route::Shelf));
        assert_eq!(*router.current(), Route::Shelf);
        assert_eq!(router.back(), None, "栈底不再往回走");
    }
}
