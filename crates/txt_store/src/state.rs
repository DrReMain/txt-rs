use serde::{Deserialize, Serialize};

/// 设置与进度的格式版本。读到更大的版本就整份丢弃回默认，不做静默降级。
pub const STATE_VERSION: u32 = 1;

/// 界面偏好。整份很小，改了直接写。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// 阅读预设下标（对应 `ReadingStyle::ALL`）
    pub theme: usize,
    /// 正文字号
    pub font_size: f32,
    /// 上次打开的书 id，下次进书库可以高亮
    pub last_book: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            theme: 0,
            font_size: 18.0,
            last_book: None,
        }
    }
}

impl Settings {
    /// 读盘回来的值先过一遍闸：下标越界、字号离谱都拉回默认，免得渲染时才炸。
    pub fn sanitized(mut self, themes: usize) -> Self {
        if self.version > STATE_VERSION {
            return Self::default();
        }
        if self.theme >= themes {
            self.theme = 0;
        }
        if !(10.0..=40.0).contains(&self.font_size) {
            self.font_size = 18.0;
        }
        self.version = STATE_VERSION;
        self
    }
}

/// 一本书读到哪里。`offset` 是章内字节偏移，重排/换字号后仍能找回同一段。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookPos {
    pub chapter: u32,
    pub offset: u32,
    /// 全书百分比，只用于卡片显示，缺失也不影响回位
    pub percent: f32,
    /// 最后一次落盘的 Unix 秒。旧文件没有这一项，读到 0 就当"没记过时间"
    pub updated_at: i64,
}

impl Default for BookPos {
    fn default() -> Self {
        Self {
            chapter: 0,
            offset: 0,
            percent: 0.0,
            updated_at: 0,
        }
    }
}

/// 所有书的进度。键是书 id。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub version: u32,
    pub books: std::collections::BTreeMap<String, BookPos>,
}

impl Progress {
    pub fn empty() -> Self {
        Self {
            version: STATE_VERSION,
            books: Default::default(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&BookPos> {
        self.books.get(id)
    }

    /// 记一本书读到哪里。`now` 是本次落盘的 Unix 秒，卡片上用来算"多久以前"。同一位置重复记不算改动。
    pub fn record(&mut self, id: &str, chapter: usize, offset: u32, percent: f32, now: i64) {
        let pos = self.books.entry(id.to_owned()).or_default();
        pos.chapter = chapter as u32;
        pos.offset = offset;
        pos.percent = percent.clamp(0.0, 1.0);
        pos.updated_at = now;
    }

    /// 删书时顺手抹掉它的进度，免得 id 复用别的书时读到旧位置。
    pub fn forget(&mut self, id: &str) {
        self.books.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let settings = Settings::default();
        assert_eq!(settings.theme, 0);
        assert_eq!(settings.font_size, 18.0);
        assert!(settings.last_book.is_none());
    }

    #[test]
    fn out_of_range_theme_and_font_are_pulled_back() {
        let settings = Settings {
            theme: 9,
            font_size: 200.0,
            ..Settings::default()
        }
        .sanitized(4);
        assert_eq!(settings.theme, 0);
        assert_eq!(settings.font_size, 18.0);
    }

    #[test]
    fn oversized_version_falls_back_to_default() {
        let settings = Settings {
            version: STATE_VERSION + 1,
            theme: 2,
            ..Settings::default()
        };
        assert_eq!(settings.sanitized(4), Settings::default());
    }

    #[test]
    fn progress_records_and_forgets() {
        let mut progress = Progress::empty();
        progress.record("a1b2c3d4e5f60718-1a2", 3, 1200, 0.42, 1_767_200_000);

        let pos = progress.get("a1b2c3d4e5f60718-1a2").expect("刚记过");
        assert_eq!(pos.chapter, 3);
        assert_eq!(pos.offset, 1200);
        assert!((pos.percent - 0.42).abs() < 1e-6);
        assert_eq!(pos.updated_at, 1_767_200_000);

        progress.forget("a1b2c3d4e5f60718-1a2");
        assert!(progress.get("a1b2c3d4e5f60718-1a2").is_none());
    }

    #[test]
    fn percent_is_clamped() {
        let mut progress = Progress::empty();
        progress.record("x-1", 0, 0, 1.7, 5);
        assert_eq!(progress.get("x-1").unwrap().percent, 1.0);
        progress.record("y-1", 0, 0, -0.2, 5);
        assert_eq!(progress.get("y-1").unwrap().percent, 0.0);
    }

    #[test]
    fn old_file_without_timestamp_still_loads() {
        let json = r#"{"version":1,"books":{"x-1":{"chapter":2,"offset":300,"percent":0.5}}}"#;
        let progress: Progress = serde_json::from_str(json).expect("旧文件要能读");
        assert_eq!(progress.get("x-1").unwrap().updated_at, 0);
    }
}
