use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use txt_store::{ImportOutcome, Storage, StoragePaths, StoreError};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_root(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "txt-rs-meta-test-{}-{}-{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn storage(root: &Path) -> Storage {
    Storage::open_at(StoragePaths::at(root.join("data"), root.join("cache"))).unwrap()
}

#[test]
fn import_writes_meta_and_registers_in_library() {
    let root = temp_root("register");
    let storage = storage(&root);

    let id = match storage
        .import_bytes("第一章 起\n\n正文。\n\n第二章 承\n\n正文。\n", "测试书")
        .unwrap()
    {
        ImportOutcome::Created { id, .. } => id,
        other => panic!("应当新建，实际 {other:?}"),
    };

    let meta = storage.load_meta(&id).unwrap();
    assert_eq!(meta.id, id.as_str());
    assert_eq!(meta.title, "测试书");
    assert_eq!(meta.chapters, 2, "真书两章");
    assert!(meta.source_path.is_none());

    let library = storage.load_library().unwrap().library;
    assert_eq!(library.len(), 1);
    assert_eq!(library.books[0].id, id.as_str());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn second_import_of_same_content_adds_no_duplicate_entry() {
    let root = temp_root("dedupe");
    let storage = storage(&root);

    storage.import_bytes("同一本\n", "甲").unwrap();
    let second = storage.import_bytes("同一本\n", "乙").unwrap();

    assert!(matches!(second, ImportOutcome::Existing { .. }));
    assert_eq!(storage.load_library().unwrap().library.len(), 1);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn import_file_records_title_and_source_path() {
    let root = temp_root("source");
    let storage = storage(&root);
    let source = root.join("山雨欲来.txt");
    fs::write(&source, "第一章\n\n雨。\n").unwrap();

    let id = match storage.import_file(&source).unwrap() {
        ImportOutcome::Created { id, .. } => id,
        other => panic!("应当新建，实际 {other:?}"),
    };

    let meta = storage.load_meta(&id).unwrap();
    assert_eq!(meta.title, "山雨欲来", "书名取文件主名");
    assert_eq!(meta.source_path.as_deref(), Some(source.to_str().unwrap()));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn failed_library_write_rolls_the_book_back() {
    let root = temp_root("rollback");
    let storage = storage(&root);
    fs::create_dir_all(storage.paths().library()).unwrap();

    let error = storage.import_bytes("会被回滚的书\n", "回滚").unwrap_err();
    assert!(matches!(error, StoreError::Io { .. }), "实际 {error:?}");

    let names: Vec<String> = fs::read_dir(storage.paths().books())
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.is_empty(), "登记失败必须卸掉副本，实际 {names:?}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn stale_directory_without_content_is_repaired() {
    let root = temp_root("stale");
    let storage = storage(&root);

    let id = match storage.import_bytes("残骸修复\n", "书").unwrap() {
        ImportOutcome::Created { id, .. } => id,
        other => panic!("应当新建，实际 {other:?}"),
    };

    fs::remove_file(storage.paths().content(&id)).unwrap();
    let again = storage.import_bytes("残骸修复\n", "书").unwrap();

    match again {
        ImportOutcome::Created { id: new_id, .. } => assert_eq!(new_id, id),
        other => panic!("残骸应当被重建，实际 {other:?}"),
    }
    assert!(storage.paths().content(&id).is_file());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn two_different_books_keep_their_order() {
    let root = temp_root("order");
    let storage = storage(&root);

    storage.import_bytes("第一本\n", "甲").unwrap();
    storage.import_bytes("第二本\n", "乙").unwrap();

    let titles: Vec<String> = storage
        .load_library()
        .unwrap()
        .library
        .books
        .iter()
        .map(|b| b.title.clone())
        .collect();
    assert_eq!(titles, vec!["甲".to_string(), "乙".to_string()]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn corrupt_library_still_accepts_new_books() {
    let root = temp_root("degraded");
    let storage = storage(&root);
    fs::write(storage.paths().library(), "{ 坏掉的 json").unwrap();

    let outcome = storage.import_bytes("新书\n", "新").unwrap();

    assert!(matches!(outcome, ImportOutcome::Created { .. }));
    assert_eq!(storage.load_library().unwrap().library.len(), 1);
    fs::remove_dir_all(&root).unwrap();
}
