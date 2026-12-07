// 书号来自数据层：路由与数据源认的是同一个编号
pub use txt_core::BookId;

// 一个"位置"：界面上停在哪，由它唯一决定。
// 参数必须放在这里——一旦有了 history，参数放在别处就会和位置脱钩
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Route {
    Shelf,
    Reading { book: BookId, chapter: u32 },
}
