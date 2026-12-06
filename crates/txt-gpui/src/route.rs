// 书籍标识。L10 接入存储后换成真正的 id 类型，这里先用序号占位
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BookId(pub u64);

// 一个"位置"：界面上停在哪，由它唯一决定。
// 参数必须放在这里——一旦有了 history，参数放在别处就会和位置脱钩
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Route {
    Shelf,
    Reading { book: BookId, chapter: usize },
}
