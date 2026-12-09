use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::domain::Position;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

impl Appearance {
    pub const fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// 最近阅读位置（持久化用，比 `Position` 多存一条文件路径）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub chapter: usize,
    pub offset: usize,
}

impl From<Position> for Progress {
    fn from(position: Position) -> Self {
        Self {
            chapter: position.chapter,
            offset: position.offset,
        }
    }
}

impl From<Progress> for Position {
    fn from(progress: Progress) -> Self {
        Self {
            chapter: progress.chapter,
            offset: progress.offset,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReaderConfig {
    pub appearance: Appearance,
    pub font_size: f32,
    pub line_height: f32,
    /// 上次打开的文件（web 端存文件名/句柄，桌面端存绝对路径）
    pub last_file: Option<String>,
    pub progress: Option<Progress>,
}

impl Default for ReaderConfig {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            font_size: 18.0,
            line_height: 1.8,
            last_file: None,
            progress: None,
        }
    }
}

impl ReaderConfig {
    pub const MIN_FONT_SIZE: f32 = 12.0;
    pub const MAX_FONT_SIZE: f32 = 40.0;

    /// 读不出来就给默认值 —— 配置文件坏了不该让应用起不来。
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        match serde_json::from_slice(&bytes) {
            Ok(config) => config,
            Err(err) => {
                log::warn!("配置文件解析失败，使用默认值：{err}");
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, bytes)
    }

    pub fn bump_font_size(&mut self, delta: f32) {
        self.font_size = (self.font_size + delta).clamp(Self::MIN_FONT_SIZE, Self::MAX_FONT_SIZE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_through_json() {
        let config = ReaderConfig {
            appearance: Appearance::Light,
            font_size: 24.0,
            line_height: 2.0,
            last_file: Some("/tmp/a.txt".into()),
            progress: Some(Progress {
                chapter: 3,
                offset: 120,
            }),
        };
        let bytes = serde_json::to_vec(&config).unwrap();
        let back: ReaderConfig = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(back.appearance, Appearance::Light);
        assert_eq!(back.font_size, 24.0);
        assert_eq!(back.progress.unwrap().chapter, 3);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let config: ReaderConfig = serde_json::from_str(r#"{"fontSize": 30.0}"#).unwrap();
        assert_eq!(config.font_size, 30.0);
        assert_eq!(config.line_height, ReaderConfig::default().line_height);
    }

    #[test]
    fn font_size_is_clamped() {
        let mut config = ReaderConfig::default();
        config.bump_font_size(100.0);
        assert_eq!(config.font_size, ReaderConfig::MAX_FONT_SIZE);
        config.bump_font_size(-100.0);
        assert_eq!(config.font_size, ReaderConfig::MIN_FONT_SIZE);
    }
}
