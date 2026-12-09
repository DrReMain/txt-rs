use txt_core::{Book, BookEntry, BookId, LibraryStore, TocEntry};

use crate::feature::reading::{OpenAt, Opening, Paragraph};
use crate::feature::shelf::ShelfBook;

use super::session::Session;

// 数据适配层：把 `LibraryStore` 的原始形状摊成视图直接能吃的东西。
// 视图不查数据、也不自己拼段落——需要正文的地方都从这里拿。
//
// 这里持有 `Box<dyn LibraryStore>` 而不是 `Arc<...>`：导入要能收新书，
// 而书库是 Root 独占的状态，没必要为了共享再套一层锁。
pub struct Library {
    store: Box<dyn LibraryStore>,
}

impl Library {
    pub fn new(store: Box<dyn LibraryStore>) -> Self {
        Self { store }
    }

    pub fn store(&self) -> &dyn LibraryStore {
        self.store.as_ref()
    }

    // 收一本新书。`None` 说明这个数据源只读（假数据源没实现 insert）
    pub fn import(&mut self, book: Book) -> Option<BookEntry> {
        self.store.insert(book)
    }

    pub fn entries(&self) -> Vec<BookEntry> {
        self.store.list()
    }

    // 删书。`None` 说明没这本书，或数据源只读；成功时把账目交出去，
    // 调用方靠它写回执（"已删除《xxx》"）和清掉这本书的进度
    pub fn remove(&mut self, book: &BookId) -> Option<BookEntry> {
        self.store.remove(book)
    }

    pub fn toc(&self, book: &BookId) -> Vec<TocEntry> {
        self.store.toc(book)
    }

    pub fn chapter_total(&self, book: &BookId) -> u32 {
        self.store.toc(book).len() as u32
    }

    // 书库卡片：账目 + 会话里记着的进度
    pub fn shelf_books(&self, session: &Session) -> Vec<ShelfBook> {
        self.entries()
            .into_iter()
            .map(|entry| {
                let percent = session.progress(&entry.id);
                ShelfBook::new(entry, percent)
            })
            .collect()
    }

    // 装配一章。正文在这里向数据源要一次，段落连同"章内起始字节"一起交出去
    pub fn opening(&self, book: &BookId, number: u32, at: OpenAt) -> Option<Opening> {
        let chapter = self.store.chapter(book, number)?;
        let text = self.store.text(book)?;
        let total = self.chapter_total(book);

        Some(Opening {
            book: book.clone(),
            chapter: chapter.clone(),
            total,
            paras: paragraphs(&text[chapter.body.start as usize..chapter.body.end as usize]),
            before: chapter.body.start,
            book_bytes: text.len() as u32,
            at,
        })
    }
}

// 正文 → 段落。每段记下自己的章内起始字节：
// 窗口是字节窗口，进度也按字节算，没有这个偏移就没法和行表对上
pub fn paragraphs(body: &str) -> Vec<Paragraph> {
    let mut paras = Vec::new();
    let mut at_byte = 0u32;

    for line in body.split('\n') {
        let line_start = at_byte;
        at_byte += line.len() as u32 + 1;

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lead = line.len() - line.trim_start().len();
        paras.push(Paragraph {
            start: line_start + lead as u32,
            text: trimmed.to_owned(),
        });
    }

    paras
}

// 目录项统一措辞：没有标题的章回落成"第 N 章"。
// 阅读页、目录抽屉、进度胶囊都用这一个，措辞不会各处不同
pub fn toc_label(entry: &TocEntry) -> String {
    chapter_title(entry.title.as_deref(), entry.number)
}

pub fn chapter_title(title: Option<&str>, number: u32) -> String {
    title
        .map(str::to_owned)
        .unwrap_or_else(|| format!("第 {number} 章"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_keep_byte_offsets_inside_the_chapter() {
        let body = "第一段。\n\n第二段。\n";
        let paras = paragraphs(body);

        assert_eq!(paras.len(), 2);
        assert_eq!(paras[0].start, 0);
        assert_eq!(
            &body[paras[1].start as usize..],
            "第二段。\n",
            "空行也算字节"
        );
        assert_eq!(paras[1].text, "第二段。");
    }

    #[test]
    fn leading_spaces_are_skipped_in_the_offset() {
        let paras = paragraphs("　　缩进的一段。\n");

        let body = "　　缩进的一段。\n";
        assert_eq!(&body[paras[0].start as usize..], "缩进的一段。\n");
        assert_eq!(paras[0].text, "缩进的一段。");
    }
}
