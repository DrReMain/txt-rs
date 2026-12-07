use std::sync::Arc;

use crate::book::{Book, BookId, Chapter};
use crate::store::{BookEntry, LibraryStore};

// fixture 全部是合成文本：不引用任何作品原文，因此没有版权风险。
// 书名叫什么只影响界面上显示的一行字，正文与任何同名作品无关。
//
// 拟真度靠"长度分布"而不是"真字句"：
// - 有 200 字以上的长段，也有 10 来字的短句
// - 有对话、有诗词式短行、有跨段的长句
// - 章长从 100 字到 800 字都有，章节数从 3 到 14 都有（目录要能滚）
// - 极端样本里有一个不分段的巨段、一个只有一行的章、一个没有标题的前言
const HONGLOU: &str = include_str!("../fixtures/honglou.txt");
const XIYOU: &str = include_str!("../fixtures/xiyou.txt");
const RULIN: &str = include_str!("../fixtures/rulin.txt");
const EXTREME: &str = include_str!("../fixtures/extreme.txt");

// 纯内存的假数据源。它的价值不在于"假"，而在于它和真实解析器实现同一个 trait：
// 将来换成真存储时，界面一行不改
pub struct MockLibrary {
    books: Vec<Book>,
}

impl MockLibrary {
    pub fn new() -> Self {
        Self {
            books: vec![
                Book::new("红楼梦", HONGLOU),
                Book::new("西游记", XIYOU),
                Book::new("儒林外史", RULIN),
                Book::new("极端样本", EXTREME),
            ],
        }
    }

    fn find(&self, id: &BookId) -> Option<&Book> {
        self.books.iter().find(|book| book.id() == *id)
    }

    #[cfg(test)]
    fn raw(&self) -> &[Book] {
        &self.books
    }
}

impl Default for MockLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl LibraryStore for MockLibrary {
    fn books(&self) -> Vec<BookEntry> {
        self.books
            .iter()
            .map(|book| BookEntry {
                id: book.id(),
                title: book.title().to_owned(),
                chapters: book.chapter_count(),
                bytes: book.bytes(),
            })
            .collect()
    }

    fn toc(&self, book: BookId) -> Option<Vec<(u32, Option<String>)>> {
        Some(self.find(&book)?.toc())
    }

    fn chapter(&self, book: BookId, number: u32) -> Option<Chapter> {
        self.find(&book)?.chapter(number).cloned()
    }

    fn text(&self, book: BookId) -> Option<Arc<str>> {
        Some(self.find(&book)?.text().clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_has_four_books_with_unique_ids() {
        let library = MockLibrary::new();
        let entries = library.books();

        assert_eq!(entries.len(), 4);

        let mut ids: Vec<String> = entries.iter().map(|e| e.id.as_str().to_owned()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 4, "书目编号必须唯一");
    }

    #[test]
    fn every_book_splits_into_chapters() {
        for book in MockLibrary::new().raw() {
            assert!(
                book.chapter_count() >= 3,
                "《{}》只有 {} 章",
                book.title(),
                book.chapter_count()
            );
        }
    }

    #[test]
    fn toc_matches_the_book_and_every_chapter_is_readable() {
        let library = MockLibrary::new();

        for entry in library.books() {
            let toc = library.toc(entry.id.clone()).expect("书目里的书必须有目录");
            assert_eq!(toc.len() as u32, entry.chapters);

            for (number, title) in toc {
                let chapter = library
                    .chapter(entry.id.clone(), number)
                    .expect("目录里的每一章都要能取到");
                assert_eq!(chapter.title, title);
                assert!(
                    !library
                        .text(entry.id.clone())
                        .expect("全文必须在")
                        .is_empty()
                );
            }
        }
    }

    #[test]
    fn chapter_numbers_are_continuous() {
        for book in MockLibrary::new().raw() {
            let numbers: Vec<u32> = book.chapters().iter().map(|c| c.number).collect();
            let expected: Vec<u32> = (1..=book.chapter_count()).collect();
            assert_eq!(numbers, expected, "《{}》章号不连续", book.title());
        }
    }

    #[test]
    fn extreme_sample_covers_the_edges() {
        let library = MockLibrary::new();
        let extreme = library
            .books()
            .into_iter()
            .find(|entry| entry.title == "极端样本")
            .expect("极端样本必须在书库里");

        let toc = library.toc(extreme.id.clone()).unwrap();

        // 前言没有标题
        assert_eq!(toc[0].1, None);

        // 有一个巨段：正文里没有任何换行
        let giant = library.chapter(extreme.id.clone(), 2).unwrap();
        let text = library.text(extreme.id).unwrap();
        let body = &text[giant.body.start as usize..giant.body.end as usize];
        assert!(!body.trim().contains('\n'), "巨段里不该有换行，用来压排版");
        assert!(body.trim().chars().count() > 300);
    }

    #[test]
    fn unknown_book_or_chapter_is_none() {
        let library = MockLibrary::new();
        let missing = BookId::derive(1, 2);

        assert!(library.toc(missing.clone()).is_none());
        assert!(library.chapter(missing.clone(), 1).is_none());
        assert!(library.text(missing).is_none());

        let first = library.books()[0].id.clone();
        assert!(library.chapter(first, 999).is_none());
    }
}
