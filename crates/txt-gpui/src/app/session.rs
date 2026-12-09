use std::collections::HashMap;

use txt_core::BookId;

use crate::feature::reading::FONT_SIZE_DEFAULT;
use crate::theme::paper::{self, PaperKind};

// 阅读偏好：纸张与字号。它们不属于任何一本书，翻章、回书库再进来都该保持
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preferences {
    pub paper: PaperKind,
    pub font_size: f32,
}

// 会话状态：偏好的真源 + 每本书读到哪了。
//
// 这是落盘的接缝。等存储层落地，`remember` / `progress` 换成读写索引即可，
// 界面不必改——书库的进度、阅读页的续读都从这两个方法取数
#[derive(Debug)]
pub struct Session {
    prefs: Preferences,
    progress: HashMap<BookId, f32>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            prefs: Preferences {
                paper: paper::default_kind(),
                font_size: FONT_SIZE_DEFAULT,
            },
            progress: HashMap::new(),
        }
    }

    pub fn preferences(&self) -> Preferences {
        self.prefs
    }

    pub fn paper(&self) -> PaperKind {
        self.prefs.paper
    }

    pub fn font_size(&self) -> f32 {
        self.prefs.font_size
    }

    pub fn set_paper(&mut self, kind: PaperKind) -> bool {
        if self.prefs.paper == kind {
            return false;
        }
        self.prefs.paper = kind;
        true
    }

    pub fn set_font_size(&mut self, size: f32) -> bool {
        if (self.prefs.font_size - size).abs() < f32::EPSILON {
            return false;
        }
        self.prefs.font_size = size;
        true
    }

    pub fn progress(&self, book: &BookId) -> Option<f32> {
        self.progress.get(book).copied()
    }

    pub fn remember(&mut self, book: &BookId, percent: f32) {
        self.progress.insert(book.clone(), percent.clamp(0., 1.));
    }

    // 落盘要能把进度一条条写出去。顺序不重要，写入方会自己排序或原样写出
    pub fn progress_entries(&self) -> impl Iterator<Item = (&BookId, f32)> {
        self.progress.iter().map(|(book, percent)| (book, *percent))
    }

    // 书被删了，它的进度也该跟着没了：留着就是一条永远读不到的孤魂
    pub fn forget(&mut self, book: &BookId) {
        self.progress.remove(book);
    }
}
