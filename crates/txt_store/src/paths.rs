use std::env;
use std::path::{Path, PathBuf};

use crate::book_id::BookId;
use crate::error::StoreError;

/// 环境变量覆盖：测试与"便携模式"都靠它，避免碰真实用户目录。
pub const ENV_HOME: &str = "TXT_RS_HOME";

/// 两个根：data（书、进度、设置）与 cache（可删的派生数据）。
///
/// 只承认这两个根，卸载时删干净即可。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePaths {
    data: PathBuf,
    cache: PathBuf,
}

impl StoragePaths {
    /// 按平台惯例推导两个根；Web 与移动端由调用方自己给（它们的"目录"不是文件系统）。
    pub fn discover() -> Result<Self, StoreError> {
        if let Some(home) = env::var_os(ENV_HOME) {
            let data = PathBuf::from(home);
            let cache = data.join("cache");
            return Ok(Self { data, cache });
        }

        let data = platform_data_dir()?;
        let cache = platform_cache_dir(&data);
        Ok(Self { data, cache })
    }

    pub fn at(data: impl Into<PathBuf>, cache: impl Into<PathBuf>) -> Self {
        Self {
            data: data.into(),
            cache: cache.into(),
        }
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn cache(&self) -> &Path {
        &self.cache
    }

    pub fn books(&self) -> PathBuf {
        self.data.join("books")
    }

    pub fn cache_books(&self) -> PathBuf {
        self.cache.join("books")
    }

    pub fn library(&self) -> PathBuf {
        self.data.join("library.json")
    }

    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    pub fn progress(&self) -> PathBuf {
        self.data.join("progress.json")
    }

    pub fn book(&self, id: &BookId) -> PathBuf {
        self.books().join(id.as_str())
    }

    pub fn content(&self, id: &BookId) -> PathBuf {
        self.book(id).join("content.txt")
    }

    pub fn meta(&self, id: &BookId) -> PathBuf {
        self.book(id).join("meta.json")
    }

    pub fn index(&self, id: &BookId) -> PathBuf {
        self.cache_books().join(id.as_str()).join("index.idx")
    }
}

#[cfg(target_os = "windows")]
fn platform_data_dir() -> Result<PathBuf, StoreError> {
    let base = env::var_os("LOCALAPPDATA").ok_or(StoreError::NoDataDir("LOCALAPPDATA 未设置"))?;
    Ok(PathBuf::from(base).join("txt-rs"))
}

#[cfg(target_os = "macos")]
fn platform_data_dir() -> Result<PathBuf, StoreError> {
    let home = env::var_os("HOME").ok_or(StoreError::NoDataDir("HOME 未设置"))?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("txt-rs"))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_data_dir() -> Result<PathBuf, StoreError> {
    Err(StoreError::NoDataDir(
        "该平台没有默认数据目录，请用 StoragePaths::at 显式指定",
    ))
}

#[cfg(target_os = "macos")]
fn platform_cache_dir(_data: &Path) -> PathBuf {
    match env::var_os("HOME") {
        Some(home) => PathBuf::from(home)
            .join("Library")
            .join("Caches")
            .join("txt-rs"),
        // 推导到数据目录旁边只是兜底：macOS 正常永远走上面那支。
        None => _data.join("cache"),
    }
}

#[cfg(not(target_os = "macos"))]
fn platform_cache_dir(data: &Path) -> PathBuf {
    // Windows 与兜底都放在数据目录下的 cache 子目录：同一个父级，删两个目录就干净。
    data.join("cache")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn with_home<T>(home: &Path, f: impl FnOnce() -> T) -> T {
        let previous: Option<OsString> = env::var_os(ENV_HOME);
        // SAFETY: 测试内串行使用，且只在本测试作用域改这一条变量。
        unsafe { env::set_var(ENV_HOME, home) };
        let value = f();
        match previous {
            Some(old) => unsafe { env::set_var(ENV_HOME, old) },
            None => unsafe { env::remove_var(ENV_HOME) },
        }
        value
    }

    fn sample_id() -> BookId {
        BookId::derive(0xdead_beef, 0x4d2)
    }

    #[test]
    fn env_override_shifts_both_roots_under_one_directory() {
        let home = Path::new("C:/tmp/txt-rs-home");
        let paths = with_home(home, StoragePaths::discover).unwrap();

        assert_eq!(paths.data(), home);
        assert_eq!(paths.cache(), home.join("cache"));
    }

    #[test]
    fn book_paths_are_composed_under_data() {
        let paths = StoragePaths::at("C:/data", "C:/cache");
        let id = sample_id();

        assert_eq!(paths.books(), Path::new("C:/data/books"));
        assert_eq!(
            paths.content(&id),
            Path::new("C:/data/books/00000000deadbeef-4d2/content.txt")
        );
        assert_eq!(
            paths.meta(&id),
            Path::new("C:/data/books/00000000deadbeef-4d2/meta.json")
        );
        assert_eq!(paths.library(), Path::new("C:/data/library.json"));
        assert_eq!(paths.settings(), Path::new("C:/data/settings.json"));
    }

    #[test]
    fn index_lives_in_cache_not_data() {
        let paths = StoragePaths::at("C:/data", "C:/cache");

        assert_eq!(
            paths.index(&sample_id()),
            Path::new("C:/cache/books/00000000deadbeef-4d2/index.idx"),
            "索引是可删的派生数据，必须落在 cache 根"
        );
    }

    #[test]
    fn paths_are_pure_computation() {
        let paths = StoragePaths::at("C:/data", "C:/cache");
        let id = sample_id();

        assert_eq!(paths.content(&id), paths.content(&id));
    }
}
