//! 文档模型：整本书 + 章节索引 + 位置换算。
//!
//! 这里刻意用「char 偏移」而不是 byte 偏移：CJK 文本里按字节算位置，一旦混进
//! emoji 或多字节标点就会错位。代价是 `char_to_byte` 是 O(n)，骨架阶段够用；
//! 真要处理几十 MB 的书，下一步是换 `rope`（zed 就是这么干的）或缓存行索引。

use std::ops::Range;

use thiserror::Error;

use crate::domain::Encoding;

#[derive(Debug, Error)]
pub enum DocumentError {
    #[error("文件是空的")]
    Empty,
    #[error("文件看起来是 UTF-8（带 BOM），但内容不是合法 UTF-8")]
    BadUtf8,
    #[error("读取文件失败：{0}")]
    Io(#[from] std::io::Error),
}

/// 一章。`range` 是 char 偏移区间（左闭右开），指向 `Document::text()`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chapter {
    pub title: String,
    pub range: Range<usize>,
}

impl Chapter {
    pub fn char_len(&self) -> usize {
        self.range.end.saturating_sub(self.range.start)
    }
}

/// 阅读位置。用 `(章节号, 章内偏移)` 而不是全局 char 偏移，
/// 因为章节可能被重新切分（改字号、改解析规则），章内偏移更稳。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub chapter: usize,
    pub offset: usize,
}

#[derive(Clone, Debug)]
pub struct Document {
    text: String,
    encoding: Encoding,
    chapters: Vec<Chapter>,
    char_len: usize,
}

impl Document {
    /// 用纯文本构造。CJK 按 `char` 计数，不做任何编码猜测。
    pub fn from_text(text: impl Into<String>) -> Self {
        let text = text.into();
        let char_len = text.chars().count();
        let chapters = split_chapters(&text, char_len);
        Self {
            text,
            encoding: Encoding::Utf8,
            chapters,
            char_len,
        }
    }

    /// 从磁盘读到的原始字节构造。
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DocumentError> {
        let (text, encoding) = crate::domain::encoding::decode(bytes)?;
        if text.trim().is_empty() {
            return Err(DocumentError::Empty);
        }
        let char_len = text.chars().count();
        let chapters = split_chapters(&text, char_len);
        Ok(Self {
            text,
            encoding,
            chapters,
            char_len,
        })
    }

    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, DocumentError> {
        Self::from_bytes(&std::fs::read(path)?)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    pub fn char_len(&self) -> usize {
        self.char_len
    }

    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    pub fn chapter_text(&self, index: usize) -> Option<&str> {
        let chapter = self.chapters.get(index)?;
        Some(char_slice(&self.text, chapter.range.clone()))
    }

    /// 某一章内的一个 char 窗口，用来做「按页渲染」的最小切片。
    pub fn slice_chapter(&self, index: usize, offset: usize, len: usize) -> Option<&str> {
        let chapter = self.chapters.get(index)?;
        let start = (chapter.range.start + offset).min(chapter.range.end);
        let end = (start + len).min(chapter.range.end);
        Some(char_slice(&self.text, start..end))
    }

    pub fn chapter_index_at(&self, char_index: usize) -> usize {
        let idx = char_index.min(self.char_len);
        match self.chapters.binary_search_by(|chapter| {
            if idx < chapter.range.start {
                std::cmp::Ordering::Greater
            } else if idx >= chapter.range.end {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }) {
            Ok(index) => index,
            // 落在章节间隙（比如两章标题之间的空行）时退到前一章
            Err(index) => index.saturating_sub(1),
        }
    }

    pub fn position_at(&self, char_index: usize) -> Position {
        let chapter = self.chapter_index_at(char_index);
        let start = self.chapters[chapter].range.start;
        Position {
            chapter,
            offset: char_index.min(self.char_len).saturating_sub(start),
        }
    }

    pub fn char_index(&self, position: Position) -> usize {
        let chapter = position.chapter.min(self.chapters.len().saturating_sub(1));
        let start = self.chapters[chapter].range.start;
        (start + position.offset).min(self.chapters[chapter].range.end)
    }
}

fn char_slice(text: &str, range: Range<usize>) -> &str {
    let start = char_to_byte(text, range.start);
    let end = char_to_byte(text, range.end);
    &text[start..end]
}

fn char_to_byte(text: &str, nth: usize) -> usize {
    text.char_indices()
        .nth(nth)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

const CN_DIGITS: &str = "零一二三四五六七八九十百千0123456789";
const CN_UNITS: &str = "章回节卷篇集部";

/// 章节标题识别。刻意做得宽松（"第 X 章/回/节/卷/篇/集/部" 开头，且整行不长），
/// 因为 txt 没有元数据，标题只能靠启发式。
///
/// 反向条件很重要：正文里"他翻到第二章正文那里"这种句子也会以"第二章"开头，
/// 所以只要出现句读符号（。！？，；、）就判定为正文而不是标题。
fn is_chapter_heading(line: &str) -> bool {
    const SENTENCE_MARKS: &str = "。！？，；、…";

    if line.chars().count() > 40 {
        return false;
    }
    if line.chars().any(|ch| SENTENCE_MARKS.contains(ch)) {
        return false;
    }
    let mut chars = line.chars();
    if chars.next() != Some('第') {
        return false;
    }
    let mut digits = 0usize;
    for ch in chars {
        if CN_DIGITS.contains(ch) {
            digits += 1;
            continue;
        }
        return digits > 0 && CN_UNITS.contains(ch);
    }
    false
}

fn split_chapters(text: &str, char_len: usize) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = Vec::new();
    let mut cursor = 0usize;

    for line in text.split_inclusive('\n') {
        let line_chars = line.chars().count();
        let trimmed = line.trim();
        if !trimmed.is_empty() && is_chapter_heading(trimmed) {
            if let Some(last) = chapters.last_mut() {
                last.range.end = cursor;
            }
            chapters.push(Chapter {
                title: trimmed.to_string(),
                range: cursor..char_len,
            });
        }
        cursor += line_chars;
    }

    if chapters.is_empty() {
        return vec![Chapter {
            title: "全文".to_string(),
            range: 0..char_len,
        }];
    }

    // 第一章标题之前的内容（书名、简介、作者的话）单独留一章
    if let Some(first_start) = chapters.first().map(|chapter| chapter.range.start) {
        if first_start > 0 {
            chapters.insert(
                0,
                Chapter {
                    title: "序".to_string(),
                    range: 0..first_start,
                },
            );
        }
    }

    chapters
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "书名：测试\n作者：某人\n\n第一章 起点\n这是第一章的正文。\n还有第二行。\n\n第二章 转折\n第二章正文。\n\n第三章 结束\n完。\n";

    #[test]
    fn splits_on_chapter_headings() {
        let doc = Document::from_text(SAMPLE);
        let titles: Vec<&str> = doc
            .chapters()
            .iter()
            .map(|chapter| chapter.title.as_str())
            .collect();
        assert_eq!(titles, ["序", "第一章 起点", "第二章 转折", "第三章 结束"]);
    }

    #[test]
    fn chapter_text_matches_offsets() {
        let doc = Document::from_text(SAMPLE);
        let second = doc.chapters()[1].range.clone();
        assert_eq!(
            doc.chapter_text(1).unwrap(),
            "第一章 起点\n这是第一章的正文。\n还有第二行。\n\n"
        );
        assert_eq!(second.end - second.start, doc.chapters()[1].char_len());
    }

    #[test]
    fn position_roundtrip_across_chapters() {
        let doc = Document::from_text(SAMPLE);
        for char_index in [0, 5, 20, 40, doc.char_len()] {
            let position = doc.position_at(char_index);
            let back = doc.char_index(position);
            let chapter = &doc.chapters()[position.chapter];
            assert!(back >= chapter.range.start && back <= chapter.range.end);
        }
    }

    #[test]
    fn plain_text_becomes_single_chapter() {
        let doc = Document::from_text("没有章节标记的一段文字。");
        assert_eq!(doc.chapters().len(), 1);
        assert_eq!(doc.chapters()[0].title, "全文");
    }

    #[test]
    fn slice_chapter_is_bounded() {
        let doc = Document::from_text(SAMPLE);
        let slice = doc.slice_chapter(1, 6, 3).unwrap();
        assert_eq!(slice.chars().count(), 3);
        // 越界时截断，不 panic
        assert!(doc.slice_chapter(1, 9999, 3).unwrap().is_empty());
    }
}
