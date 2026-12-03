use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use txt_store::{BookPos, Progress, Settings, Storage, StoragePaths};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn job(tag: &str) -> (PathBuf, Storage) {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "txt-rs-state-{}-{}-{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let storage = Storage::open_at(StoragePaths::at(root.join("data"), root.join("cache"))).unwrap();
    (root, storage)
}

#[test]
fn settings_roundtrip() {
    let (root, storage) = job("settings");
    assert_eq!(storage.load_settings(), Settings::default(), "没写过就是默认值");

    let settings = Settings {
        theme: 2,
        font_size: 21.0,
        last_book: Some("a1b2c3d4e5f60718-1a2".to_owned()),
        ..Settings::default()
    };
    storage.save_settings(&settings).unwrap();

    assert_eq!(storage.load_settings(), settings);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn progress_roundtrip() {
    let (root, storage) = job("progress");
    let mut progress = Progress::empty();
    progress.record("a1b2c3d4e5f60718-1a2", 5, 4096, 0.3, 1_767_200_000);
    storage.save_progress(&progress).unwrap();

    let loaded = storage.load_progress();
    assert_eq!(
        loaded.get("a1b2c3d4e5f60718-1a2"),
        Some(&BookPos {
            chapter: 5,
            offset: 4096,
            percent: 0.3,
            updated_at: 1_767_200_000,
        })
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn broken_state_files_fall_back_to_defaults() {
    let (root, storage) = job("broken");
    fs::write(storage.paths().settings(), b"{ this is not json").unwrap();
    fs::write(storage.paths().progress(), b"\x00\x01\x02").unwrap();

    assert_eq!(storage.load_settings(), Settings::default());
    assert!(storage.load_progress().books.is_empty(), "坏文件不该让程序起不来");

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn newer_state_version_is_ignored() {
    let (root, storage) = job("future");
    let json = r#"{"version": 9, "books": {"x-1": {"chapter": 1, "offset": 2, "percent": 0.0}}}"#;
    fs::write(storage.paths().progress(), json).unwrap();

    assert!(
        storage.load_progress().books.is_empty(),
        "版本比本程序新，宁可当没读过也不按旧规则猜"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn saving_settings_is_atomic_and_leaves_no_tmp() {
    let (root, storage) = job("tmp");
    storage.save_settings(&Settings::default()).unwrap();

    assert!(!storage.paths().settings().with_extension("json.tmp").exists());
    assert!(storage.paths().settings().is_file());
    fs::remove_dir_all(root).unwrap();
}
