use std::sync::Arc;

use crate::book::{BookId, Chapter};

// 书库里一本书的账目：不读正文就能画出的那部分
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookEntry {
    pub id: BookId,
    pub title: String,
    pub chapters: u32,
    pub bytes: u64,
}

// 客户端的唯一数据入口。视图只跟这个 trait 打交道，
// 所以 mock、内存索引、真实 txt 解析器可以互相替换
//
// `text` 返回 `Arc<str>` 而不是 `String`：全文只有一份，
// 书库、目录、阅读页拿到的是同一个分配，`Chapter.body` 在它上面切片，零拷贝
pub trait LibraryStore {
    fn books(&self) -> Vec<BookEntry>;
    fn toc(&self, book: BookId) -> Option<Vec<(u32, Option<String>)>>;
    fn chapter(&self, book: BookId, number: u32) -> Option<Chapter>;
    fn text(&self, book: BookId) -> Option<Arc<str>>;
}
