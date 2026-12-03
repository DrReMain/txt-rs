use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use txt_store::{BookId, DeleteOutcome, Storage, StoragePaths};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn job(tag: &str) -> (PathBuf, Storage) {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "txt-rs-delete-{}-{}-{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let storage = Storage::open_at(StoragePaths::at(root.join("data"), root.join("cache"))).unwrap();
    (root, storage)
}

/// 一本书的正文。用合成内容，避免混进任何真实样本。
const BODY: &str = "第一章 山道\n\n雪落下来的时候，路已经看不见了。\n\n第二章 灯\n\n灯是三更天灭的。\n";

fn import(storage: &Storage, title: &str, body: &str) -> BookId {
    match storage.import_bytes(body.as_bytes(), title).unwrap() {
        txt_store::ImportOutcome::Created { id, .. } => id,
        txt_store::ImportOutcome::Existing { id } => id,
    }
}

fn listed(storage: &Storage, id: &BookId) -> bool {
    storage
        .load_library()
        .unwrap()
        .library
        .book(id.as_str())
        .is_some()
}

#[test]
fn delete_drops_the_entry_and_the_copy() {
    let (root, storage) = job("drop");
    let id = import(&storage, "山道", BODY);

    let outcome = storage.delete_book(&id).unwrap();

    assert!(outcome.listed && outcome.payload);
    assert!(!listed(&storage, &id), "清单里不该再有它");
    assert!(!storage.paths().book(&id).exists(), "副本目录必须删掉");
    assert!(!storage.paths().content(&id).exists());

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn delete_only_touches_the_targeted_book() {
    let (root, storage) = job("others");
    let keep = import(&storage, "灯", BODY);
    let gone = import(&storage, "山道", "第一章 别的书\n\n另一段合成正文。\n");

    storage.delete_book(&gone).unwrap();

    assert!(listed(&storage, &keep));
    assert!(storage.paths().content(&keep).is_file());
    assert_eq!(storage.load_library().unwrap().library.len(), 1);

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn delete_twice_is_harmless() {
    let (root, storage) = job("twice");
    let id = import(&storage, "山道", BODY);

    storage.delete_book(&id).unwrap();
    let again = storage.delete_book(&id).unwrap();

    assert_eq!(again, DeleteOutcome::default(), "第二次删应该什么都不发生");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn delete_cleans_up_an_unlisted_stray_copy() {
    let (root, storage) = job("stray");
    let id = import(&storage, "山道", BODY);

    // 先把清单摘掉，留下一个"没人认领"的副本目录
    let mut library = storage.load_library().unwrap().library;
    library.books.retain(|entry| entry.id != id.as_str());
    storage.save_library(&library).unwrap();
    assert!(storage.paths().book(&id).is_dir());

    let outcome = storage.delete_book(&id).unwrap();

    assert!(!outcome.listed, "清单里本来就没有");
    assert!(outcome.payload, "但副本还在，应该被清掉");
    assert!(!storage.paths().book(&id).exists());

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn delete_keeps_working_when_the_copy_is_already_gone() {
    let (root, storage) = job("missing");
    let id = import(&storage, "山道", BODY);
    fs::remove_dir_all(Path::new(&storage.paths().book(&id))).unwrap();

    let outcome = storage.delete_book(&id).unwrap();

    assert!(outcome.listed, "清单里有它");
    assert!(!outcome.payload, "副本早就没了");
    assert!(!listed(&storage, &id));

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_deleted_book_can_be_imported_again() {
    let (root, storage) = job("again");
    let id = import(&storage, "山道", BODY);
    storage.delete_book(&id).unwrap();

    let fresh = import(&storage, "山道", BODY);

    assert_eq!(fresh, id, "内容一样，id 应该一样");
    assert!(listed(&storage, &id));
    assert!(storage.paths().content(&id).is_file());

    fs::remove_dir_all(root).unwrap();
}
