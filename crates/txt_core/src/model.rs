use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct ChapterMeta {
    pub start: u32,
    pub len: u32,
    pub title: Box<str>,
}

impl ChapterMeta {
    pub fn new(start: u32, len: u32, title: impl Into<Box<str>>) -> Self {
        Self {
            start,
            len,
            title: title.into(),
        }
    }

    pub fn end(&self) -> u32 {
        self.start + self.len
    }

    pub fn range(&self) -> core::ops::Range<u32> {
        self.start..self.end()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BookMeta {
    pub source_bytes: u32,
    pub chapters: Vec<ChapterMeta>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MetaError {
    #[error("第 {index} 章长度为0")]
    EmptyChapter { index: usize },

    #[error("第 {index} 章的 start + len 超出 u32 范围")]
    Overflow { index: usize },

    #[error("第 {index} 章应起始于 {expected}，实际起始于 {actual}")]
    Discontinuous {
        index: usize,
        expected: u32,
        actual: u32,
    },

    #[error("全书 source_bytes 为 {source_bytes}，但章节只覆盖到 {actual}")]
    NotEndingAtSource { source_bytes: u32, actual: u32 },
}

impl BookMeta {
    pub fn validate(&self) -> Result<(), MetaError> {
        let mut expected = 0u32;

        for (index, chapter) in self.chapters.iter().enumerate() {
            if chapter.len == 0 {
                return Err(MetaError::EmptyChapter { index });
            }

            if chapter.start.checked_add(chapter.len).is_none() {
                return Err(MetaError::Overflow { index });
            }

            if chapter.start != expected {
                return Err(MetaError::Discontinuous {
                    index,
                    expected,
                    actual: chapter.start,
                });
            }

            expected = chapter.end();
        }

        if expected != self.source_bytes {
            return Err(MetaError::NotEndingAtSource {
                source_bytes: self.source_bytes,
                actual: expected,
            });
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapter(start: u32, len: u32, title: &str) -> ChapterMeta {
        ChapterMeta::new(start, len, title)
    }

    #[test]
    fn contiguous_book_is_valid() {
        let book = BookMeta {
            source_bytes: 30,
            chapters: vec![chapter(0, 10, "序"), chapter(10, 20, "第一章")],
        };

        assert!(book.validate().is_ok());
        assert_eq!(book.chapters[1].end(), 30);
        assert_eq!(book.chapters[1].range(), 10..30);
    }

    #[test]
    fn gap_is_rejected() {
        let book = BookMeta {
            source_bytes: 30,
            chapters: vec![chapter(0, 10, "序"), chapter(12, 18, "第一章")],
        };

        assert_eq!(
            book.validate(),
            Err(MetaError::Discontinuous {
                index: 1,
                expected: 10,
                actual: 12,
            })
        );
    }

    #[test]
    fn first_chapter_must_start_at_zero() {
        let book = BookMeta {
            source_bytes: 30,
            chapters: vec![chapter(5, 25, "第一章")],
        };

        assert_eq!(
            book.validate(),
            Err(MetaError::Discontinuous {
                index: 0,
                expected: 0,
                actual: 5
            })
        );
    }

    #[test]
    fn empty_chapter_is_rejected() {
        let book = BookMeta {
            source_bytes: 10,
            chapters: vec![chapter(0, 10, "序"), chapter(10, 0, "空标题")],
        };

        assert_eq!(book.validate(), Err(MetaError::EmptyChapter { index: 1 }));
    }

    #[test]
    fn end_overflow_is_rejected() {
        let book = BookMeta {
            source_bytes: 0,
            chapters: vec![chapter(u32::MAX - 5, 10, "溢出")],
        };

        assert_eq!(book.validate(), Err(MetaError::Overflow { index: 0 }));
    }

    #[test]
    fn coverage_must_match_source_bytes() {
        let book = BookMeta {
            source_bytes: 40,
            chapters: vec![chapter(0, 10, "序")],
        };

        assert_eq!(
            book.validate(),
            Err(MetaError::NotEndingAtSource {
                source_bytes: 40,
                actual: 10,
            })
        );
    }

    #[test]
    fn default_book_is_valid_but_empty() {
        let book = BookMeta::default();

        assert!(book.validate().is_ok());
        assert!(book.chapters.is_empty());
        assert_eq!(book.source_bytes, 0);
    }

    #[test]
    fn display_message_is_readable() {
        let err = MetaError::Discontinuous {
            index: 3,
            expected: 100,
            actual: 120,
        };

        assert_eq!(err.to_string(), "第 3 章应起始于 100，实际起始于 120");
    }
}
