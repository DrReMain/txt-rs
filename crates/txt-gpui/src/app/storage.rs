use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use txt_core::{Book, BookEntry, BookId, Chapter, LibraryStore, TocEntry, mock};

use super::session::Session;

// 数据目录：所有落盘的东西都在这一个目录下
//
//   library.tsv   书库索引：一行一本（书号 / 章数 / 字节数 / 书名）
//   books/<id>.txt  解码后的正文（UTF-8），书号就是文件名的全部
//   state.tsv     偏好与阅读进度
//
// 三个文件都是纯文本、行协议：没有二进制格式就没有版本迁移的负担，
// 出错时用户还能用记事本打开看一眼
pub fn default_root() -> PathBuf {
    // 环境变量优先：便携模式与测试都能把数据挪到别处，不去碰用户目录
    if let Some(dir) = std::env::var_os("TXT_RS_HOME") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("txt-rs");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/txt-rs");
    }
    PathBuf::from(".txt-rs")
}

const INDEX: &str = "library.tsv";
const STATE: &str = "state.tsv";
const BOOKS: &str = "books";

// 落盘失败的形状。读盘用 io::Error 就够，这里只加一条"文件内容看不懂"
#[derive(Debug)]
pub enum StoreError {
    Io(std::io::Error),
    Corrupt(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "{err}"),
            Self::Corrupt(line) => write!(f, "书库索引这一行看不懂：{line}"),
        }
    }
}

impl From<std::io::Error> for StoreError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

// 磁盘上的书库。
//
// 索引在内存里，正文按需读、读到的解析结果（`Book`）缓存起来：
// 一本书只解析一次，`toc` / `chapter` / `text` 之后都从缓存里取。
// 缓存用 `Mutex` 而不是 `RefCell`，是因为 trait 方法都收 `&self`，
// 而 `LibraryStore` 的实现不保证只被 UI 线程用过
pub struct DiskStore {
    root: PathBuf,
    records: Vec<BookEntry>,
    books: Mutex<HashMap<BookId, Arc<Book>>>,
}

impl DiskStore {
    // 打开书库。索引不存在时用 `seeds` 初始化一次（只在第一次启动时发生）
    pub fn open(root: impl Into<PathBuf>, seeds: Vec<Book>) -> Result<Self, StoreError> {
        let root = root.into();
        std::fs::create_dir_all(root.join(BOOKS))?;

        let mut store = Self {
            root,
            records: Vec::new(),
            books: Mutex::new(HashMap::new()),
        };

        if store.root.join(INDEX).is_file() {
            store.load_index()?;
            return Ok(store);
        }

        for book in seeds {
            store.insert(book);
        }
        store.write_index()?;
        Ok(store)
    }

    // 只读库，不播种：测试与"空书架起步"用
    pub fn empty(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        Self::open(root, Vec::new())
    }

    fn book_path(&self, id: &BookId) -> PathBuf {
        self.root.join(BOOKS).join(format!("{id}.txt"))
    }

    fn load_index(&mut self) -> Result<(), StoreError> {
        let text = std::fs::read_to_string(self.root.join(INDEX))?;
        self.records.clear();
        for line in text.lines() {
            // 空行与注释行跳过；坏行不该让整个书库打不开
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            match parse_record(line) {
                Some(entry) => self.records.push(entry),
                // 坏行只丢这一本，不丢整个库
                None => continue,
            }
        }
        Ok(())
    }

    // 索引每次都整份重写：几百行、几 KB，比"就地插入"的崩溃一致性简单得多
    fn write_index(&self) -> Result<(), StoreError> {
        let mut text = String::from("# txt-rs library v1\n");
        for entry in &self.records {
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                entry.id,
                entry.chapters,
                entry.bytes,
                escape(&entry.title)
            ));
        }
        write_atomic(&self.root.join(INDEX), &text)
    }

    fn read_book(&self, entry: &BookEntry) -> Option<Arc<Book>> {
        if let Some(book) = self.books.lock().ok()?.get(&entry.id) {
            return Some(book.clone());
        }
        let text = std::fs::read_to_string(self.book_path(&entry.id)).ok()?;
        let book = Arc::new(Book::try_new(entry.title.clone(), text).ok()?);
        self.books
            .lock()
            .ok()?
            .insert(entry.id.clone(), book.clone());
        Some(book)
    }
}

impl LibraryStore for DiskStore {
    fn list(&self) -> Vec<BookEntry> {
        self.records.clone()
    }

    fn toc(&self, book: &BookId) -> Vec<TocEntry> {
        let Some(entry) = self.records.iter().find(|entry| &entry.id == book) else {
            return Vec::new();
        };
        self.read_book(entry)
            .map(|book| book.toc())
            .unwrap_or_default()
    }

    fn chapter(&self, book: &BookId, number: u32) -> Option<Chapter> {
        let entry = self.records.iter().find(|entry| &entry.id == book)?;
        self.read_book(entry)?.chapter(number).cloned()
    }

    fn text(&self, book: &BookId) -> Option<Arc<str>> {
        let entry = self.records.iter().find(|entry| &entry.id == book)?;
        Some(self.read_book(entry)?.text().clone())
    }

    // 导入：先写正文，再改索引——万一中途断电，最坏是留下一个没被索引到的正文文件，
    // 而不是一条指向不存在正文的记录
    fn insert(&mut self, book: Book) -> Option<BookEntry> {
        let entry = BookEntry {
            id: book.id(),
            title: book.title().to_owned(),
            chapters: book.chapter_count(),
            bytes: book.bytes(),
        };
        if self.records.iter().any(|known| known.id == entry.id) {
            return Some(entry);
        }

        let path = self.book_path(&entry.id);
        write_atomic(&path, book.text().as_ref()).ok()?;

        if let Ok(mut books) = self.books.lock() {
            books.insert(entry.id.clone(), Arc::new(book));
        }
        self.records.push(entry.clone());
        self.write_index().ok()?;
        Some(entry)
    }

    // 删书：先改索引，再删正文（反过来的话，中途失败会剩一条指向空文件的记录，
    // 打开那本书就是一张白纸；而"索引里没有、盘上多一个孤儿文件"只是浪费几十 KB）
    fn remove(&mut self, book: &BookId) -> Option<BookEntry> {
        let index = self.records.iter().position(|known| &known.id == book)?;
        let entry = self.records.remove(index);
        if let Ok(mut books) = self.books.lock() {
            books.remove(book);
        }
        self.write_index().ok()?;
        // 正文已经没用；删不掉（被占用/权限）不该让"删书"整体失败
        let _ = std::fs::remove_file(self.book_path(&entry.id));
        Some(entry)
    }
}

// 先写同目录下的临时文件再 rename：目标是"要么旧内容、要么新内容"，不会有半截文件
fn write_atomic(path: &Path, text: &str) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

// 书名里可能有制表符、换行，落盘要转义，读回来再还原
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn parse_record(line: &str) -> Option<BookEntry> {
    let mut parts = line.split('\t');
    let id = BookId::parse(parts.next()?)?;
    let chapters = parts.next()?.parse().ok()?;
    let bytes = parts.next()?.parse().ok()?;
    let title = unescape(parts.next()?);
    Some(BookEntry {
        id,
        title,
        chapters,
        bytes,
    })
}

// 偏好与进度。缺失、坏行都当"没有"，不该因为一个坏数字就打不开书
pub fn load_session(root: &Path) -> Session {
    let mut session = Session::new();
    let Ok(text) = std::fs::read_to_string(root.join(STATE)) else {
        return session;
    };

    for line in text.lines() {
        let mut parts = line.split('\t');
        match parts.next() {
            Some("paper") => {
                if let Some(kind) = parts
                    .next()
                    .and_then(crate::theme::paper::PaperKind::from_code)
                {
                    session.set_paper(kind);
                }
            }
            Some("font") => {
                if let Some(size) = parts.next().and_then(|value| value.parse::<f32>().ok()) {
                    session.set_font_size(size);
                }
            }
            Some("progress") => {
                let (Some(id), Some(percent)) = (
                    parts.next().and_then(BookId::parse),
                    parts.next().and_then(|value| value.parse::<f32>().ok()),
                ) else {
                    continue;
                };
                session.remember(&id, percent);
            }
            _ => continue,
        }
    }
    session
}

pub fn save_session(root: &Path, session: &Session) -> Result<(), StoreError> {
    let mut text = String::from("# txt-rs state v1\n");
    text.push_str(&format!("paper\t{}\n", session.paper().code()));
    text.push_str(&format!("font\t{}\n", session.font_size()));
    for (id, percent) in session.progress_entries() {
        text.push_str(&format!("progress\t{id}\t{percent:.4}\n"));
    }
    write_atomic(&root.join(STATE), &text)
}

// 打开真正的书库：第一次启动用四本合成样本填一下，之后全部读索引
pub fn open_store(root: &Path) -> Result<Box<dyn LibraryStore>, StoreError> {
    Ok(Box::new(DiskStore::open(root, mock::seed_books())?))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 每个测试一个独立目录，跑完删掉
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("txt-rs-store-{name}"));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("临时目录要能建");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn imported_books_survive_a_reopen() {
        let dir = TempDir::new("reopen");
        let text = "第一章 甲\n正文一\n第二章 乙\n正文二\n";

        {
            let mut store = DiskStore::empty(dir.path()).expect("空库要能开");
            assert!(store.list().is_empty(), "新目录应该是空书架");
            let entry = store
                .insert(Book::new("落盘的書", text))
                .expect("磁盘书库要收得下新书");
            assert_eq!(entry.chapters, 2);
        }

        let store = DiskStore::empty(dir.path()).expect("重开要能读到索引");
        let listed = store.list();
        assert_eq!(listed.len(), 1, "重开之后书要还在");
        assert_eq!(listed[0].title, "落盘的書");
        assert_eq!(store.toc(&listed[0].id).len(), 2);
        let chapter = store.chapter(&listed[0].id, 1).expect("第一章要能取到");
        let full = store.text(&listed[0].id).expect("正文要在");
        assert_eq!(
            full[chapter.body.start as usize..chapter.body.end as usize].trim(),
            "正文一"
        );
    }

    // 书名带制表符/换行时，索引不被打散，读回来还是原样
    #[test]
    fn titles_with_separators_round_trip() {
        let dir = TempDir::new("escape");
        let title = "带\t制表符\n还有换行\\的书";

        let mut store = DiskStore::empty(dir.path()).unwrap();
        store.insert(Book::new(title, "第一章 甲\n正文\n")).unwrap();
        drop(store);

        let store = DiskStore::empty(dir.path()).unwrap();
        assert_eq!(store.list()[0].title, title);
    }

    // 坏行只丢那一本，不该让整个书库打不开
    #[test]
    fn a_corrupt_line_does_not_hide_the_rest() {
        let dir = TempDir::new("corrupt");
        let mut store = DiskStore::empty(dir.path()).unwrap();
        store
            .insert(Book::new("好的", "第一章 甲\n正文\n"))
            .unwrap();
        drop(store);

        let index = dir.path().join(INDEX);
        let mut text = std::fs::read_to_string(&index).unwrap();
        text.push_str("这不是一条记录\n");
        std::fs::write(&index, text).unwrap();

        let store = DiskStore::empty(dir.path()).unwrap();
        assert_eq!(store.list().len(), 1, "好记录还得在");
    }

    #[test]
    fn removing_a_book_takes_its_text_with_it() {
        let dir = TempDir::new("remove");
        let mut store = DiskStore::empty(dir.path()).unwrap();
        let gone = store
            .insert(Book::new("要删的", "第一章 甲\n正文\n"))
            .unwrap();
        let kept = store
            .insert(Book::new("留下的", "第一章 乙\n正文\n"))
            .unwrap();
        let path = dir.path().join(BOOKS).join(format!("{}.txt", gone.id));
        assert!(path.is_file(), "书要先真的落盘");

        let removed = store.remove(&gone.id).expect("删掉的书要交回账目");
        assert_eq!(removed.title, "要删的");
        assert!(!path.is_file(), "正文文件不该留在盘上");
        assert!(store.remove(&gone.id).is_none(), "删第二次不该有东西");
        drop(store);

        let store = DiskStore::empty(dir.path()).unwrap();
        let listed = store.list();
        assert_eq!(listed.len(), 1, "重开之后只剩一本");
        assert_eq!(listed[0].id, kept.id);
        assert!(store.text(&gone.id).is_none(), "删掉的书不该还能读到正文");
    }

    #[test]
    fn first_boot_seeds_the_samples_and_later_boots_do_not() {
        let dir = TempDir::new("seed");

        let seeded = DiskStore::open(dir.path(), mock::seed_books()).unwrap();
        assert_eq!(seeded.list().len(), 4, "第一次启动要有四本样本");
        drop(seeded);

        // 之后即使再传种子也不该重复播种：索引已经在
        let reopened = DiskStore::open(dir.path(), mock::seed_books()).unwrap();
        assert_eq!(reopened.list().len(), 4);
    }

    #[test]
    fn session_round_trips_and_ignores_junk() {
        let dir = TempDir::new("state");
        let mut session = Session::new();
        session.set_paper(crate::theme::paper::PaperKind::Rice);
        session.set_font_size(21.);
        session.remember(&BookId::derive(7, 99), 0.42);

        save_session(dir.path(), &session).unwrap();
        let loaded = load_session(dir.path());

        assert_eq!(loaded.paper(), crate::theme::paper::PaperKind::Rice);
        assert_eq!(loaded.font_size(), 21.);
        assert_eq!(loaded.progress(&BookId::derive(7, 99)), Some(0.42));

        // 坏行不该污染读到的那些
        std::fs::write(
            dir.path().join(STATE),
            "paper\t不存在的纸\nfont\t不是数字\nprogress\t坏书号\t0.5\nprogress\tbad\n",
        )
        .unwrap();
        let loaded = load_session(dir.path());
        assert_eq!(loaded.paper(), crate::theme::paper::default_kind());
        assert_eq!(loaded.font_size(), Session::new().font_size());
    }

    #[test]
    fn missing_state_file_is_just_defaults() {
        let dir = TempDir::new("state-missing");

        let session = load_session(dir.path());
        assert_eq!(session.paper(), crate::theme::paper::default_kind());
        assert_eq!(session.font_size(), Session::new().font_size());
    }
}
