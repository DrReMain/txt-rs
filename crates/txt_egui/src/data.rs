//! 书库数据来源：native 直接读写磁盘，wasm 端还没有文件系统。

use txt_store::BookEntry;

/// 界面上的一份书库快照。读盘失败时 `books` 为空、`notice` 带原因。
pub struct Shelf {
    pub books: Vec<BookEntry>,
    pub notice: Option<String>,
}

impl Shelf {
    pub fn total_bytes(&self) -> u64 {
        self.books.iter().map(|book| book.bytes).sum()
    }
}

/// 打开系统文件对话框挑 .txt。取消或平台不支持时返回空。
#[cfg(not(target_arch = "wasm32"))]
pub fn pick_txt_files() -> Vec<std::path::PathBuf> {
    rfd::FileDialog::new()
        .add_filter("TXT", &["txt"])
        .pick_files()
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub fn pick_txt_files() -> Vec<std::path::PathBuf> {
    Vec::new()
}

/// 后台导入线程回传的消息。每次都只带足以写提示条的信息，不带整份书库。
pub enum ImportMsg {
    Done { title: String },
    Duplicate { title: String },
    Failed { name: String, error: String },
    Finished { imported: usize, duplicated: usize, failed: usize },
}

/// 起一个后台线程，把 `paths` 逐个导进书库。导入是同步阻塞的，放主线程会卡住整帧。
/// 线程内只开一次 `Storage`，失败的文件记下名字继续下一个，不中断整批。
#[cfg(not(target_arch = "wasm32"))]
pub fn start_import(
    paths: Vec<std::path::PathBuf>,
) -> Option<std::sync::mpsc::Receiver<ImportMsg>> {
    use std::sync::mpsc;
    use txt_store::{ImportOutcome, Storage};

    let (tx, rx) = mpsc::channel();

    std::thread::spawn(move || {
        let store = match Storage::open() {
            Ok(store) => store,
            Err(error) => {
                for path in &paths {
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    let _ = tx.send(ImportMsg::Failed {
                        name,
                        error: format!("打开数据目录失败：{error}"),
                    });
                }
                let _ = tx.send(ImportMsg::Finished {
                    imported: 0,
                    duplicated: 0,
                    failed: paths.len(),
                });
                return;
            }
        };

        let mut imported = 0usize;
        let mut duplicated = 0usize;
        let mut failed = 0usize;

        for path in &paths {
            let name = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());

            match store.import_file(path) {
                Ok(ImportOutcome::Created { id, .. }) => {
                    let title = store
                        .load_library()
                        .ok()
                        .and_then(|report| {
                            report
                                .library
                                .books
                                .into_iter()
                                .find(|book| book.id == id.as_str())
                                .map(|book| book.title)
                        })
                        .unwrap_or(name);
                    imported += 1;
                    let _ = tx.send(ImportMsg::Done { title });
                }
                Ok(ImportOutcome::Existing { .. }) => {
                    duplicated += 1;
                    let _ = tx.send(ImportMsg::Duplicate { title: name });
                }
                Err(error) => {
                    failed += 1;
                    let _ = tx.send(ImportMsg::Failed {
                        name,
                        error: error.to_string(),
                    });
                }
            }
        }

        let _ = tx.send(ImportMsg::Finished {
            imported,
            duplicated,
            failed,
        });
    });

    Some(rx)
}

#[cfg(target_arch = "wasm32")]
pub fn start_import(
    _paths: Vec<std::path::PathBuf>,
) -> Option<std::sync::mpsc::Receiver<ImportMsg>> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
impl Shelf {
    pub fn load() -> Self {
        use txt_store::Storage;

        let store = match Storage::open() {
            Ok(store) => store,
            Err(error) => {
                return Self {
                    books: Vec::new(),
                    notice: Some(format!("打开数据目录失败：{error}")),
                };
            }
        };

        match store.load_library() {
            Ok(report) => Self {
                books: report.library.books,
                notice: report
                    .backup
                    .map(|path| format!("书库清单损坏，原文件已隔离到 {}", path.display())),
            },
            Err(error) => Self {
                books: Vec::new(),
                notice: Some(format!("读取书库失败：{error}")),
            },
        }
    }

    /// 导入一个外部文件并重新读盘。返回 `Ok(Some(书名))` 表示新书，`Ok(None)` 表示已存在。
    pub fn import_file(&mut self, source: &std::path::Path) -> Result<Option<String>, String> {
        use txt_store::{ImportOutcome, Storage};

        let store = Storage::open().map_err(|error| format!("打开数据目录失败：{error}"))?;
        let outcome = store
            .import_file(source)
            .map_err(|error| error.to_string())?;

        let (created, id) = match &outcome {
            ImportOutcome::Created { id, .. } => (true, id.as_str().to_owned()),
            ImportOutcome::Existing { id } => (false, id.as_str().to_owned()),
        };

        *self = Self::load();

        if created {
            Ok(self
                .books
                .iter()
                .find(|book| book.id == id)
                .map(|book| book.title.clone()))
        } else {
            Ok(None)
        }
    }

    /// 批量删库内副本。返回真删掉的条数；部分失败时把失败的 id 拼进错误串。
    pub fn delete_books(&mut self, ids: &[String]) -> Result<usize, String> {
        use txt_store::{BookId, Storage};

        let store = Storage::open().map_err(|error| format!("打开数据目录失败：{error}"))?;

        let mut removed = 0usize;
        let mut failed: Vec<String> = Vec::new();
        for id in ids {
            let Some(parsed) = BookId::parse(id) else {
                failed.push(id.clone());
                continue;
            };
            match store.delete_book(&parsed) {
                Ok(outcome) if outcome.listed || outcome.payload => removed += 1,
                Ok(_) => {}
                Err(_) => failed.push(id.clone()),
            }
        }

        *self = Self::load();

        if failed.is_empty() {
            Ok(removed)
        } else {
            Err(format!("{removed} 本已删，{} 本没删掉", failed.len()))
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Shelf {
    pub fn load() -> Self {
        Self {
            books: Vec::new(),
            notice: Some("网页版还没有文件系统，书库暂时不可用".to_owned()),
        }
    }

    pub fn import_file(&mut self, _source: &std::path::Path) -> Result<Option<String>, String> {
        Err("网页版暂不支持导入".to_owned())
    }

    pub fn delete_books(&mut self, _ids: &[String]) -> Result<usize, String> {
        Err("网页版暂不支持删除".to_owned())
    }
}

/// 读一本书的正文。正文是导入时落位的那份副本，不是用户的原文件。
#[cfg(not(target_arch = "wasm32"))]
pub fn open_book(book: &BookEntry) -> Result<String, String> {
    use txt_store::{BookId, Storage};

    let store = Storage::open().map_err(|error| format!("打开数据目录失败：{error}"))?;
    let id = BookId::parse(&book.id).ok_or_else(|| format!("书 id 不合法：{}", book.id))?;
    let path = store.paths().content(&id);

    std::fs::read_to_string(&path).map_err(|error| format!("读取《{}》失败：{error}", book.title))
}

#[cfg(target_arch = "wasm32")]
pub fn open_book(_book: &BookEntry) -> Result<String, String> {
    Err("网页版还没有文件系统".to_owned())
}
