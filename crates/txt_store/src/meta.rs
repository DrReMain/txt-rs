use serde::{Deserialize, Serialize};

use crate::book_id::BookId;

/// meta 格式版本，字段变化时 +1。
pub const META_VERSION: u32 = 1;

/// 一本书的落盘元数据，`books/<id>/meta.json`。
///
/// `source_path` 只作出处信息，**永远不用它去读文件**。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookMeta {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub chapters: u32,
    pub bytes: u64,
    pub imported_at: u64,
    pub source_path: Option<String>,
}

impl BookMeta {
    pub fn new(
        id: &BookId,
        title: &str,
        chapters: u32,
        bytes: u64,
        imported_at: u64,
        source_path: Option<String>,
    ) -> Self {
        Self {
            version: META_VERSION,
            id: id.as_str().to_owned(),
            title: title.to_owned(),
            chapters,
            bytes,
            imported_at,
            source_path,
        }
    }

    pub fn entry(&self) -> crate::library::BookEntry {
        crate::library::BookEntry {
            id: self.id.clone(),
            title: self.title.clone(),
            chapters: self.chapters,
            bytes: self.bytes,
            imported_at: self.imported_at,
        }
    }
}
