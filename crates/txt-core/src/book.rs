use core::fmt;
use core::ops::Range;
use std::sync::Arc;

use crate::split;

// 一本已切好章的书。
//
// 全文只存一份（`Arc<str>`），章用字节区间指进来：这样同一本书可以在书库、目录、
// 阅读页之间共享而不复制，也不需要把生命周期参数传染给上层。
#[derive(Debug, Clone)]
pub struct Book {
    id: BookId,
    title: String,
    text: Arc<str>,
    chapters: Vec<Chapter>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    // 连续，从 1 起，只表示顺序：原文写"第一回"还是"第 7 章"都只留在 title 里
    pub number: u32,
    // 原文标题行（已去掉行尾符），没有标题的章为 None
    pub title: Option<String>,
    // 指向全文的正文段，已排除标题行
    pub body: Range<u32>,
}

// 书号：由"内容指纹 + 字节数"派生，只含小写十六进制与一个连字符，可安全拼进路径
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BookId(String);

impl BookId {
    pub fn derive(hash: u64, bytes: u64) -> Self {
        Self(format!("{hash:016x}-{bytes:x}"))
    }

    // 从外部文本读回来的 id 必须过这一关，否则 `../` 就能爬出数据目录
    pub fn parse(text: &str) -> Option<Self> {
        let (hash, bytes) = text.split_once('-')?;
        if hash.len() != 16 || bytes.is_empty() || bytes.len() > 16 {
            return None;
        }
        let legal = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if !hash.bytes().chain(bytes.bytes()).all(legal) {
            return None;
        }
        Some(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn content_hash(&self) -> u64 {
        u64::from_str_radix(&self.0[..16], 16).unwrap_or(0)
    }
}

impl fmt::Debug for BookId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BookId({})", self.0)
    }
}

impl fmt::Display for BookId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

// FNV-1a 64。只为"内容变了 id 就变"，不承担密码学职责
pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

impl Book {
    pub fn new(title: impl Into<String>, text: impl Into<Arc<str>>) -> Self {
        let text = text.into();
        assert!(
            text.len() <= u32::MAX as usize,
            "单本超过 4GB 需要换 64 位偏移"
        );

        let id = BookId::derive(content_hash(text.as_bytes()), text.len() as u64);
        let chapters = split::split(&text)
            .into_iter()
            .enumerate()
            .map(|(index, part)| Chapter {
                number: index as u32 + 1,
                title: part.title,
                body: part.body,
            })
            .collect();

        Self {
            id,
            title: title.into(),
            text,
            chapters,
        }
    }

    pub fn id(&self) -> BookId {
        self.id.clone()
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn text(&self) -> &Arc<str> {
        &self.text
    }

    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    pub fn chapter_count(&self) -> u32 {
        self.chapters.len() as u32
    }

    pub fn bytes(&self) -> u64 {
        self.text.len() as u64
    }

    pub fn chapter(&self, number: u32) -> Option<&Chapter> {
        self.chapters
            .iter()
            .find(|chapter| chapter.number == number)
    }

    // 章正文（已 trim 两端空白）。借用的生命周期只活在这个调用里
    pub fn chapter_text(&self, number: u32) -> Option<&str> {
        let chapter = self.chapter(number)?;
        Some(self.text[chapter.body.start as usize..chapter.body.end as usize].trim())
    }

    // 段落视图：排版之前的临时形状，按行切、丢空行
    pub fn paragraphs(&self, number: u32) -> Vec<&str> {
        self.chapter_text(number)
            .map(|text| {
                text.lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    // 目录：只够画侧栏，不带正文
    pub fn toc(&self) -> Vec<(u32, Option<String>)> {
        self.chapters
            .iter()
            .map(|chapter| (chapter.number, chapter.title.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "第一回 甲\n正文一\n正文二\n第二回 乙\n正文三\n";

    fn book() -> Book {
        Book::new("测试书", TEXT)
    }

    #[test]
    fn book_id_is_derived_from_content() {
        let a = book().id();
        let b = Book::new("另一个书名", TEXT).id();

        assert_eq!(a, b, "id 只看内容，不看书名");
        assert_ne!(a, Book::new("测试书", "第一回 甲\n别的正文\n").id());
        assert_eq!(BookId::parse(a.as_str()), Some(a.clone()));
    }

    #[test]
    fn id_rejects_traversal_and_uppercase() {
        for bad in [
            "../../etc",
            "00000000deadbeef",
            "00000000deadBEEF-1",
            "00000000deadbeef-",
            "b1",
        ] {
            assert!(BookId::parse(bad).is_none(), "{bad} 应被拒绝");
        }
    }

    #[test]
    fn chapters_are_numbered_in_order_and_continuous() {
        let book = book();

        assert_eq!(book.chapter_count(), 2);
        let numbers: Vec<u32> = book.chapters().iter().map(|c| c.number).collect();
        assert_eq!(numbers, vec![1, 2]);
        assert_eq!(book.chapter(1).unwrap().title.as_deref(), Some("第一回 甲"));
    }

    #[test]
    fn chapter_text_excludes_the_heading_line() {
        let book = book();

        assert_eq!(book.chapter_text(1), Some("正文一\n正文二"));
        assert_eq!(book.chapter_text(2), Some("正文三"));
        assert!(!book.chapter_text(1).unwrap().contains("第一回"));
    }

    #[test]
    fn paragraphs_drop_blank_lines() {
        let text = "第一回 甲\n\n正文一。\n\n正文二。\n";
        let book = Book::new("测试书", text);

        assert_eq!(book.paragraphs(1), vec!["正文一。", "正文二。"]);
    }

    #[test]
    fn toc_keeps_titles_and_numbers() {
        let book = book();

        assert_eq!(
            book.toc(),
            vec![
                (1, Some("第一回 甲".to_owned())),
                (2, Some("第二回 乙".to_owned())),
            ]
        );
    }
}
