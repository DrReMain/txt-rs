use serde::{Deserialize, Serialize};

/// 清单格式版本。字段结构变化时 +1；读到更大的版本直接拒绝，不做静默降级。
pub const LIBRARY_VERSION: u32 = 1;

/// 书库清单，整份落在一个 `library.json` 里。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    pub version: u32,
    pub books: Vec<BookEntry>,
}

impl Library {
    pub fn empty() -> Self {
        Self {
            version: LIBRARY_VERSION,
            books: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.books.len()
    }

    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }

    pub fn book(&self, id: &str) -> Option<&BookEntry> {
        self.books.iter().find(|entry| entry.id == id)
    }
}

/// 一本书的账目信息：只放"不读正文就能画出来的东西"。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookEntry {
    pub id: String,
    pub title: String,
    pub chapters: u32,
    pub bytes: u64,
    pub imported_at: u64,
}

/// 加载结果。`backup` 非空表示"清单坏了，已隔离原文件，给了你一份空库"。
#[derive(Debug)]
pub struct LoadReport {
    pub library: Library,
    pub backup: Option<std::path::PathBuf>,
}

impl LoadReport {
    pub fn recovered(&self) -> bool {
        self.backup.is_some()
    }
}
