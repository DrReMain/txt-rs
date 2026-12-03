use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use txt_core::decode::{DecodeError, decode};
use txt_core::pattern::SplitRules;

use crate::book_id::BookId;
use crate::error::StoreError;
use crate::library::{LIBRARY_VERSION, Library, LoadReport};
use crate::meta::BookMeta;
use crate::paths::StoragePaths;
use crate::state::{Progress, STATE_VERSION, Settings};

/// 单本上限：1 亿字节（含）。超了不读、直接拒，避免无意义的 IO。
pub const MAX_IMPORT_BYTES: u64 = 100_000_000;

/// 已打开的数据根。所有 IO 都必须经过它，客户端不许自己碰文件系统。
pub struct Storage {
    paths: StoragePaths,
}

impl Storage {
    /// 按平台默认位置打开；测试与便携模式走 `StoragePaths` + `open_at`。
    pub fn open() -> Result<Self, StoreError> {
        Self::open_at(StoragePaths::discover()?)
    }

    pub fn open_at(paths: StoragePaths) -> Result<Self, StoreError> {
        ensure_dir(paths.data())?;
        ensure_dir(paths.cache())?;
        ensure_dir(&paths.books())?;
        ensure_dir(&paths.cache_books())?;

        verify_writable(paths.data())?;
        verify_writable(paths.cache())?;

        Ok(Self { paths })
    }

    pub fn paths(&self) -> &StoragePaths {
        &self.paths
    }

    /// 读清单。文件不存在 → 空库；内容坏了 → 隔离原文件、返回空库。
    pub fn load_library(&self) -> Result<LoadReport, StoreError> {
        let path = self.paths.library();

        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LoadReport {
                    library: Library::empty(),
                    backup: None,
                });
            }
            Err(source) => {
                return Err(StoreError::Io {
                    path: path.display().to_string(),
                    source,
                });
            }
        };

        // 先解析成"版本未知"的壳，才能分辨"版本超前"与"整体损坏"。
        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => return self.recover(&path),
        };

        match value.get("version").and_then(|v| v.as_u64()) {
            Some(version) if version as u32 > LIBRARY_VERSION => {
                Err(StoreError::UnsupportedVersion {
                    version: version as u32,
                    current: LIBRARY_VERSION,
                })
            }
            Some(_) => match serde_json::from_value::<Library>(value) {
                Ok(library) => Ok(LoadReport {
                    library,
                    backup: None,
                }),
                Err(_) => self.recover(&path),
            },
            None => self.recover(&path),
        }
    }

    /// 原子写：先写 `library.json.tmp`，再 rename 覆盖。断电只可能丢 tmp。
    pub fn save_library(&self, library: &Library) -> Result<(), StoreError> {
        let path = self.paths.library();
        let text = serde_json::to_string_pretty(library).map_err(|source| StoreError::Io {
            path: path.display().to_string(),
            source: std::io::Error::other(source),
        })?;

        write_atomically(&path, text.as_bytes())
    }

    /// 导入一个外部文件：只读一次，之后一切读取都走副本。
    pub fn import_file(&self, source: &Path) -> Result<ImportOutcome, StoreError> {
        let meta = fs::metadata(source).map_err(|error| StoreError::Io {
            path: source.display().to_string(),
            source: error,
        })?;

        if meta.len() > MAX_IMPORT_BYTES {
            return Err(StoreError::TooLarge {
                bytes: meta.len(),
                limit: MAX_IMPORT_BYTES,
            });
        }

        let bytes = fs::read(source).map_err(|error| StoreError::Io {
            path: source.display().to_string(),
            source: error,
        })?;

        let title = source
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "未命名".to_owned());

        let outcome = self.import_bytes(&bytes, &title)?;

        // 来源路径是"事后补记"，失败也不该让导入失败。
        if let ImportOutcome::Created { id, .. } = &outcome
            && let Some(path) = source.to_str() {
                let _ = self.rewrite_source_path(id, Some(path.to_owned()));
            }

        Ok(outcome)
    }

    /// 导入内存中的字节，便于测试与将来的"粘贴导入"。
    pub fn import_bytes(
        &self,
        bytes: impl AsRef<[u8]>,
        title: &str,
    ) -> Result<ImportOutcome, StoreError> {
        let bytes = bytes.as_ref();

        if bytes.len() as u64 > MAX_IMPORT_BYTES {
            return Err(StoreError::TooLarge {
                bytes: bytes.len() as u64,
                limit: MAX_IMPORT_BYTES,
            });
        }

        let text = match decode(bytes) {
            Ok(text) => text,
            Err(DecodeError::InvalidByte { offset } | DecodeError::Truncated { offset }) => {
                return Err(StoreError::NotUtf8 { offset });
            }
            Err(DecodeError::Utf16) => return Err(StoreError::Utf16Unsupported),
        };

        let normalized = normalize(text);
        let bytes_len = normalized.len() as u64;
        let id = BookId::derive(
            txt_core::hash::content_hash(normalized.as_bytes()),
            bytes_len,
        );

        let book_dir = self.paths.book(&id);
        if self.paths.content(&id).is_file() {
            return Ok(ImportOutcome::Existing { id });
        }

        // 残骸：目录在但正文不在，整个删掉再来（否则 rename 会因目标存在失败）。
        if book_dir.exists() {
            remove_dir(&book_dir)?;
        }

        let tmp_dir = tmp_dir_of(&book_dir);
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).map_err(|source| StoreError::CreateDir {
            path: tmp_dir.display().to_string(),
            source,
        })?;

        let meta = match self.write_payload(&tmp_dir, &id, &normalized, title, bytes_len) {
            Ok(meta) => meta,
            Err(error) => {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err(error);
            }
        };

        if let Err(source) = fs::rename(&tmp_dir, &book_dir) {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(StoreError::Io {
                path: book_dir.display().to_string(),
                source,
            });
        }

        // 副本就位之后才登记；登记失败必须反登记，否则清单会指向不存在的书。
        if let Err(error) = self.register(&meta) {
            let _ = fs::remove_dir_all(&book_dir);
            return Err(error);
        }

        Ok(ImportOutcome::Created {
            id,
            bytes: bytes_len,
        })
    }

    /// 在临时目录里补齐正文与 meta，返回待登记的账目。
    fn write_payload(
        &self,
        tmp_dir: &Path,
        id: &BookId,
        text: &str,
        title: &str,
        bytes: u64,
    ) -> Result<BookMeta, StoreError> {
        write_file(&tmp_dir.join("content.txt"), text.as_bytes())?;

        let chapters = txt_core::split::split(text, &SplitRules::default())
            .chapters
            .len() as u32;

        let meta = BookMeta::new(id, title, chapters, bytes, now_secs(), None);
        let json = serde_json::to_string_pretty(&meta).map_err(|source| StoreError::Io {
            path: tmp_dir.display().to_string(),
            source: std::io::Error::other(source),
        })?;
        write_file(&tmp_dir.join("meta.json"), json.as_bytes())?;

        Ok(meta)
    }

    /// 把一本新书追加进清单（读可能已降级，写一定原子）。
    fn register(&self, meta: &BookMeta) -> Result<(), StoreError> {
        let mut library = self.load_library()?.library;
        library.books.push(meta.entry());
        self.save_library(&library)
    }

    fn rewrite_source_path(&self, id: &BookId, source: Option<String>) -> Result<(), StoreError> {
        let path = self.paths.meta(id);
        let text = fs::read_to_string(&path).map_err(|error| StoreError::Io {
            path: path.display().to_string(),
            source: error,
        })?;
        let mut meta: BookMeta = serde_json::from_str(&text).map_err(|error| StoreError::Io {
            path: path.display().to_string(),
            source: std::io::Error::other(error),
        })?;
        meta.source_path = source;
        let json = serde_json::to_string_pretty(&meta).map_err(|error| StoreError::Io {
            path: path.display().to_string(),
            source: std::io::Error::other(error),
        })?;
        write_atomically(&path, json.as_bytes())
    }

    pub fn load_meta(&self, id: &BookId) -> Result<BookMeta, StoreError> {
        let path = self.paths.meta(id);
        let text = fs::read_to_string(&path).map_err(|error| StoreError::Io {
            path: path.display().to_string(),
            source: error,
        })?;

        serde_json::from_str(&text).map_err(|error| StoreError::Io {
            path: path.display().to_string(),
            source: std::io::Error::other(error),
        })
    }

    /// 删掉一本书的副本与缓存。
    ///
    /// 顺序是"先摘清单、再删目录"：清单指向不存在的目录会让书库直接崩，反过来只会剩一个
    /// 无人引用的目录，下次导入同一文件时还能当残骸清掉。所以宁可有残留目录。
    pub fn delete_book(&self, id: &BookId) -> Result<DeleteOutcome, StoreError> {
        let mut library = self.load_library()?.library;
        let listed = library.books.iter().position(|entry| entry.id == id.as_str());

        if let Some(index) = listed {
            library.books.remove(index);
            self.save_library(&library)?;
        }

        let payload = self.remove_payload(id)?;
        // 缓存清不掉不算删除失败：正文已经没了，缓存只是可重建的垃圾。
        let _ = fs::remove_dir_all(self.paths.cache_books().join(id.as_str()));

        Ok(DeleteOutcome {
            listed: listed.is_some(),
            payload,
        })
    }

    /// 读设置。文件缺失或坏掉都回默认——界面偏好不值得为它报错。
    pub fn load_settings(&self) -> Settings {
        read_state(&self.paths.settings()).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), StoreError> {
        self.write_state(&self.paths.settings(), settings)
    }

    /// 读进度。同样的道理：坏掉就当没读过，不打扰用户。
    pub fn load_progress(&self) -> Progress {
        read_state::<Progress>(&self.paths.progress())
            .filter(|progress| progress.version <= STATE_VERSION)
            .unwrap_or_else(Progress::empty)
    }

    pub fn save_progress(&self, progress: &Progress) -> Result<(), StoreError> {
        self.write_state(&self.paths.progress(), progress)
    }

    fn write_state<T: serde::Serialize>(&self, path: &Path, value: &T) -> Result<(), StoreError> {
        let text = serde_json::to_string_pretty(value).map_err(|source| StoreError::Io {
            path: path.display().to_string(),
            source: std::io::Error::other(source),
        })?;
        write_atomically(path, text.as_bytes())
    }

    /// 删 `books/<id>`，目录本来就不在也算成功。
    fn remove_payload(&self, id: &BookId) -> Result<bool, StoreError> {
        let dir = self.paths.book(id);
        if !dir.exists() {
            return Ok(false);
        }
        remove_dir(&dir)?;
        Ok(true)
    }

    /// 把坏文件挪到旁边，让"用户数据没被静默删掉"这件事成立。
    fn recover(&self, path: &Path) -> Result<LoadReport, StoreError> {
        let backup = next_free(self.paths.data(), "library.json.corrupt");

        fs::rename(path, &backup).map_err(|source| StoreError::Io {
            path: path.display().to_string(),
            source,
        })?;

        Ok(LoadReport {
            library: Library::empty(),
            backup: Some(backup),
        })
    }
}

/// 导入结果：新入库，或命中已有副本。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportOutcome {
    Created { id: BookId, bytes: u64 },
    Existing { id: BookId },
}

/// 删除结果：`listed` 说清单里原本有没有它，`payload` 说副本目录是不是真被删掉了。
/// 两个都 false 表示本来就什么都没有，调用方可以当作已经删完。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeleteOutcome {
    pub listed: bool,
    pub payload: bool,
}

fn ensure_dir(path: &Path) -> Result<(), StoreError> {
    if path.is_dir() {
        return Ok(());
    }

    if path.exists() {
        return Err(StoreError::NotADirectory {
            path: path.display().to_string(),
        });
    }

    fs::create_dir_all(path).map_err(|source| StoreError::CreateDir {
        path: path.display().to_string(),
        source,
    })
}

/// 真写一次再删掉。权限位与只读挂载只有动手才知道。
fn verify_writable(dir: &Path) -> Result<(), StoreError> {
    let probe = dir.join(".write-probe");

    fs::write(&probe, b"ok").map_err(|source| StoreError::Unwritable {
        path: dir.display().to_string(),
        source,
    })?;

    fs::remove_file(&probe).map_err(|source| StoreError::Unwritable {
        path: dir.display().to_string(),
        source,
    })
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

fn next_free(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(stem);
    if !first.exists() {
        return first;
    }

    for index in 1..1000u32 {
        let candidate = dir.join(format!("{stem}.{index}"));
        if !candidate.exists() {
            return candidate;
        }
    }

    dir.join(format!("{stem}.overflow"))
}

/// 行尾规范化：CRLF 与孤立 CR 一律折成 LF。无 `\r` 时不进入替换循环。
fn normalize(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }

    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(index) = rest.find('\r') {
        out.push_str(&rest[..index]);
        out.push('\n');
        let after = &rest[index + 1..];
        rest = after.strip_prefix('\n').unwrap_or(after);
    }

    out.push_str(rest);
    out
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let mut file = fs::File::create(path).map_err(|source| StoreError::Io {
        path: path.display().to_string(),
        source,
    })?;

    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|source| StoreError::Io {
            path: path.display().to_string(),
            source,
        })
}

/// `<id>.tmp`：与目标同分区，rename 才能原子完成。
fn tmp_dir_of(book_dir: &Path) -> PathBuf {
    let mut name: OsString = book_dir.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    book_dir.with_file_name(name)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn remove_dir(path: &Path) -> Result<(), StoreError> {
    fs::remove_dir_all(path).map_err(|source| StoreError::Io {
        path: path.display().to_string(),
        source,
    })
}

/// 读一份 JSON 状态文件。缺失、读不出来、解析失败一律 `None`。
fn read_state<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// `xxx.tmp` → `xxx`：同目录 rename，原子且不留中间态。
fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let tmp = tmp_path(path);
    write_file(&tmp, bytes)?;
    fs::rename(&tmp, path).map_err(|source| StoreError::Io {
        path: path.display().to_string(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// 用空闲编号造一个只属于本测试的临时目录，测完删掉。
    fn temp_root(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "txt-rs-store-test-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn open_creates_the_four_directories() {
        let root = temp_root("create");
        let paths = StoragePaths::at(root.join("data"), root.join("cache"));

        let storage = Storage::open_at(paths.clone()).unwrap();

        assert!(paths.data().is_dir());
        assert!(paths.cache().is_dir());
        assert!(paths.books().is_dir());
        assert!(paths.cache_books().is_dir());
        assert_eq!(storage.paths(), &paths);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn open_is_idempotent() {
        let root = temp_root("again");
        let paths = StoragePaths::at(root.join("data"), root.join("cache"));

        Storage::open_at(paths.clone()).unwrap();
        Storage::open_at(paths.clone()).unwrap();

        assert!(paths.books().is_dir());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn open_leaves_no_probe_file_behind() {
        let root = temp_root("probe");
        let paths = StoragePaths::at(root.join("data"), root.join("cache"));

        Storage::open_at(paths.clone()).unwrap();

        assert!(!paths.data().join(".write-probe").exists());
        assert!(!paths.cache().join(".write-probe").exists());
        assert_eq!(
            fs::read_dir(paths.data()).unwrap().count(),
            1,
            "只剩 books 目录"
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn file_blocking_the_data_root_is_rejected() {
        let root = temp_root("blocked");
        let data = root.join("data");
        fs::write(&data, b"not a dir").unwrap();
        let paths = StoragePaths::at(data, root.join("cache"));

        let error = Storage::open_at(paths).err().expect("应当报错");

        assert!(
            matches!(error, StoreError::NotADirectory { .. }),
            "数据根被普通文件占住时必须明确报 NotADirectory，实际是 {error:?}"
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn error_message_carries_the_offending_path() {
        let root = temp_root("message");
        let data = root.join("data");
        fs::write(&data, b"not a dir").unwrap();
        let paths = StoragePaths::at(data.clone(), root.join("cache"));

        let error = Storage::open_at(paths).err().expect("应当报错");
        let text = error.to_string();

        assert!(
            text.contains(&data.display().to_string()),
            "错误信息里必须能看到是哪个路径，实际是 {text}"
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
