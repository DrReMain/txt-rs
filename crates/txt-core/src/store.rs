use std::sync::Arc;

use crate::book::{Book, BookId, Chapter};

// 书库里一本书的账目：不读正文就能画出的那部分
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookEntry {
    pub id: BookId,
    pub title: String,
    pub chapters: u32,
    pub bytes: u64,
}

// 目录里的一行。标题缺省时由界面回落成"第 N 章"，数据层不替它编
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    pub number: u32,
    pub title: Option<String>,
}

// 客户端的唯一数据入口。视图只跟这个 trait 打交道，
// 所以 mock、内存索引、真实 txt 解析器可以互相替换。
//
// 方法都收 `&BookId`：书号是字符串，不该为了查一次而复制一遍。
// `text` 返回 `Arc<str>` 而不是 `String`：全文只有一份，
// 书库、目录、阅读页拿到的是同一个分配，`Chapter.body` 在它上面切片，零拷贝。
//
// 这是导入与落盘的接缝：真实实现要做的（选文件、探测编码、写索引、缓存行表）
// 全部藏在 trait 背后，界面层看不到，也不需要改。
pub trait LibraryStore {
    fn list(&self) -> Vec<BookEntry>;
    fn toc(&self, book: &BookId) -> Vec<TocEntry>;
    fn chapter(&self, book: &BookId, number: u32) -> Option<Chapter>;
    fn text(&self, book: &BookId) -> Option<Arc<str>>;

    // 一本书的账目，找不到就没有。默认实现省得每个调用点都自己找
    fn entry(&self, book: &BookId) -> Option<BookEntry> {
        self.list().into_iter().find(|entry| &entry.id == book)
    }

    // 收一本新书。返回落库后的账目；`None` 表示这个数据源只读，不收新书
    // （默认给 `None`，是为了让"只读的假数据源"不必实现它）。
    // 同一本书（内容相同 → 同一个 id）重复导入时，实现应当返回已有账目而不是收第二份
    fn insert(&mut self, _book: Book) -> Option<BookEntry> {
        None
    }

    // 删掉一本书，返回它原来在书库里的位置（`None` 表示没这本书，或数据源只读）。
    // 只删账目不动正文的实现是有 bug 的：删书的意义就是连正文一起还回去
    fn remove(&mut self, _book: &BookId) -> Option<BookEntry> {
        None
    }
}
