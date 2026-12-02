use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model::ChapterMeta;

/// 二进制布局的版本号：字段顺序、字段类型、整体语义一变就 +1
pub const FORMAT_VERSION: u32 = 1;

/// 折章规则的版本号：阈值、标题模式、单位表一变就 +1
pub const SPLIT_RULE_VERSION: u32 = 1;

/// 索引文件可接受的字节上限，解码之前就拦掉。
pub const MAX_INDEX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum IndexError {
    #[error("索引文件过大：{size} 字节，上限 {limit} 字节")]
    Oversized { size: usize, limit: usize },

    #[error("索引编码失败：{0}")]
    Encode(postcard::Error),

    #[error("索引字节无法解析：{0}")]
    Corrupt(postcard::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookIndex {
    pub format_version: u32,
    pub split_rule_version: u32,
    pub content_hash: u64,
    pub source_bytes: u32,
    pub chapters: Vec<ChapterMeta>,
}

impl BookIndex {
    pub fn new(content_hash: u64, source_bytes: u32, chapters: Vec<ChapterMeta>) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            split_rule_version: SPLIT_RULE_VERSION,
            content_hash,
            source_bytes,
            chapters,
        }
    }

    pub fn is_current(&self, content_hash: u64) -> bool {
        self.format_version == FORMAT_VERSION
            && self.split_rule_version == SPLIT_RULE_VERSION
            && self.content_hash == content_hash
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, IndexError> {
        postcard::to_allocvec(self).map_err(IndexError::Encode)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, IndexError> {
        if bytes.len() > MAX_INDEX_BYTES {
            return Err(IndexError::Oversized {
                size: bytes.len(),
                limit: MAX_INDEX_BYTES,
            });
        }

        postcard::from_bytes(bytes).map_err(IndexError::Corrupt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> BookIndex {
        BookIndex::new(
            0xdead_beef,
            11851,
            vec![
                ChapterMeta::new(0, 5247, "第一章"),
                ChapterMeta::new(5247, 6604, "第二章"),
            ],
        )
    }

    #[test]
    fn new_stamps_the_current_versions() {
        let index = sample();
        assert_eq!(index.format_version, FORMAT_VERSION);
        assert_eq!(index.split_rule_version, SPLIT_RULE_VERSION);
        assert_eq!(index.source_bytes, 11851);
        assert_eq!(index.chapters.len(), 2);
    }

    #[test]
    fn hash_equality_is_required() {
        assert!(sample().is_current(0xdead_beef));
        assert!(!sample().is_current(0));
    }

    #[test]
    fn stale_versions_are_rejected() {
        let mut index = sample();
        index.format_version = FORMAT_VERSION + 1;
        assert!(!index.is_current(0xdead_beef));

        let mut index = sample();
        index.split_rule_version = SPLIT_RULE_VERSION + 1;
        assert!(!index.is_current(0xdead_beef));
    }

    #[test]
    fn round_trip_preserves_every_field() {
        let index = sample();
        let bytes = index.to_bytes().unwrap();
        let back = BookIndex::from_bytes(&bytes).unwrap();

        assert_eq!(back, index);
        assert_eq!(back.chapters[1].title.as_ref(), "第二章");
    }

    #[test]
    fn bytes_are_compact() {
        let bytes = sample().to_bytes().unwrap();
        assert!(bytes.len() < 64, "两章索引不该超过 64 字节");
    }

    #[test]
    fn truncated_bytes_are_rejected() {
        let bytes = sample().to_bytes().unwrap();
        let cut = &bytes[..bytes.len() - 3];

        assert!(matches!(
            BookIndex::from_bytes(cut),
            Err(IndexError::Corrupt(_))
        ));
    }

    #[test]
    fn garbage_bytes_are_rejected() {
        assert!(matches!(
            BookIndex::from_bytes(&[0xff, 0xff, 0xff]),
            Err(IndexError::Corrupt(_))
        ));
    }

    #[test]
    fn oversized_input_is_rejected_before_decoding() {
        let huge = vec![0u8; MAX_INDEX_BYTES + 1];

        match BookIndex::from_bytes(&huge) {
            Err(IndexError::Oversized { size, limit }) => {
                assert_eq!(size, MAX_INDEX_BYTES + 1);
                assert_eq!(limit, MAX_INDEX_BYTES);
            }
            _ => panic!("应报 Oversized"),
        }
    }
}
