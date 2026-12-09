use std::sync::Arc;

use crate::book::{Book, BookId, Chapter};
use crate::store::{BookEntry, LibraryStore, TocEntry};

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

// 纯内存的假数据源。它的价值不在于"假"，而在于它与真实解析器实现同一个 trait：
// 将来换成真存储时，界面一行不改
pub struct MockLibrary {
    books: Vec<Book>,
}

impl MockLibrary {
    pub fn new() -> Self {
        Self {
            books: seed_books(),
        }
    }

    // 只有空书库：导入场景要能从一个干净的书架开始
    pub fn empty() -> Self {
        Self { books: Vec::new() }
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

// 四本合成样本本身。落盘的书库第一次启动时用它们播种，
// 于是"第一次打开有书看"这件事不依赖内存假数据
pub fn seed_books() -> Vec<Book> {
    vec![
        Book::new("红楼梦", HONGLOU),
        Book::new("西游记", XIYOU),
        Book::new("儒林外史", RULIN),
        Book::new("极端样本", EXTREME),
    ]
}

impl LibraryStore for MockLibrary {
    fn list(&self) -> Vec<BookEntry> {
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

    fn toc(&self, book: &BookId) -> Vec<TocEntry> {
        self.find(book).map(Book::toc).unwrap_or_default()
    }

    fn chapter(&self, book: &BookId, number: u32) -> Option<Chapter> {
        self.find(book)?.chapter(number).cloned()
    }

    fn text(&self, book: &BookId) -> Option<Arc<str>> {
        Some(self.find(book)?.text().clone())
    }

    // 内存书库收新书：内容相同就是同一本书，不重复收
    fn insert(&mut self, book: Book) -> Option<BookEntry> {
        let entry = BookEntry {
            id: book.id(),
            title: book.title().to_owned(),
            chapters: book.chapter_count(),
            bytes: book.bytes(),
        };
        if self.find(&entry.id).is_none() {
            self.books.push(book);
        }
        Some(entry)
    }

    // 内存书库删书：账目和正文在同一个 Vec 里，一起还回去
    fn remove(&mut self, book: &BookId) -> Option<BookEntry> {
        let index = self
            .books
            .iter()
            .position(|candidate| &candidate.id() == book)?;
        let gone = self.books.remove(index);
        Some(BookEntry {
            id: gone.id(),
            title: gone.title().to_owned(),
            chapters: gone.chapter_count(),
            bytes: gone.bytes(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_has_four_books_with_unique_ids() {
        let library = MockLibrary::new();
        let entries = library.list();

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

        for entry in library.list() {
            let toc = library.toc(&entry.id);
            assert_eq!(toc.len() as u32, entry.chapters);
            assert!(
                library.entry(&entry.id).is_some(),
                "默认的 entry 应该找得到账目"
            );

            for row in toc {
                let chapter = library
                    .chapter(&entry.id, row.number)
                    .expect("目录里的每一章都要能取到");
                assert_eq!(chapter.title, row.title);
                assert!(!library.text(&entry.id).expect("全文必须在").is_empty());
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
            .list()
            .into_iter()
            .find(|entry| entry.title == "极端样本")
            .expect("极端样本必须在书库里");

        let toc = library.toc(&extreme.id);

        // 前言没有标题
        assert_eq!(toc[0].title, None);

        // 有一个巨段：正文里没有任何换行
        let giant = library.chapter(&extreme.id, 2).unwrap();
        let text = library.text(&extreme.id).unwrap();
        let body = &text[giant.body.start as usize..giant.body.end as usize];
        assert!(!body.trim().contains('\n'), "巨段里不该有换行，用来压排版");
        assert!(body.trim().chars().count() > 300);
    }

    #[test]
    fn unknown_book_or_chapter_is_none() {
        let library = MockLibrary::new();
        let missing = BookId::derive(1, 2);

        assert!(library.toc(&missing).is_empty());
        assert!(library.chapter(&missing, 1).is_none());
        assert!(library.text(&missing).is_none());
        assert!(library.entry(&missing).is_none());

        let first = library.list()[0].id.clone();
        assert!(library.chapter(&first, 999).is_none());
    }

    // 导入：收下的书要立刻能列出、能取章、能读正文
    #[test]
    fn inserted_book_shows_up_in_the_catalogue() {
        let mut library = MockLibrary::empty();
        assert!(library.list().is_empty(), "空书库过滤应该干净");

        let entry = library
            .insert(Book::new(
                "导入的书",
                "第一章 甲\n正文一\n第二章 乙\n正文二\n",
            ))
            .expect("内存书库必须收得下新书");

        assert_eq!(entry.title, "导入的书");
        assert_eq!(entry.chapters, 2);
        assert_eq!(library.list(), vec![entry.clone()]);
        assert_eq!(library.toc(&entry.id).len(), 2);
        let chapter = library.chapter(&entry.id, 1).expect("第一章必须在");
        let text = library.text(&entry.id).expect("全文必须在");
        assert_eq!(
            text[chapter.body.start as usize..chapter.body.end as usize].trim(),
            "正文一",
            "导入之后正文要能取到"
        );
    }

    // 同一份内容导两次，不该在书架上出现两本一模一样的书
    #[test]
    fn inserting_the_same_content_twice_keeps_one_book() {
        let mut library = MockLibrary::empty();
        let text = "第一章 甲\n正文\n";

        let first = library.insert(Book::new("甲", text)).unwrap();
        let second = library.insert(Book::new("甲（副本）", text)).unwrap();

        assert_eq!(first.id, second.id, "id 只看内容");
        assert_eq!(library.list().len(), 1, "重复导入不该多出一本书");
    }
}
