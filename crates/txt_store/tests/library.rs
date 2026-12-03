use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use txt_store::{BookEntry, LIBRARY_VERSION, Library, Storage, StoragePaths, StoreError};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_root(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "txt-rs-lib-test-{}-{}-{}",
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

/// 条目里的书名、章数、字节数都是编的，取值来自公版名著。
/// 不得改用 `sample/` 下真实作品的书名或它的真实章数/体积——那些数据也是有版权的物料。
fn sample() -> Library {
    Library {
        version: LIBRARY_VERSION,
        books: vec![
            BookEntry {
                id: "b1".into(),
                title: "红楼梦".into(),
                chapters: 120,
                bytes: 1_086_400,
                imported_at: 1_767_000_000,
            },
            BookEntry {
                id: "b2".into(),
                title: "西游记".into(),
                chapters: 100,
                bytes: 902_300,
                imported_at: 1_767_000_100,
            },
        ],
    }
}

#[test]
fn missing_file_yields_empty_library() {
    let root = temp_root("missing");
    let storage = storage(&root);

    let report = storage.load_library().unwrap();

    assert!(report.library.is_empty());
    assert_eq!(report.library.version, LIBRARY_VERSION);
    assert!(!report.recovered(), "文件不存在不是损坏，不该留备份");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn save_then_load_roundtrips() {
    let root = temp_root("roundtrip");
    let storage = storage(&root);
    let expected = sample();

    storage.save_library(&expected).unwrap();
    let report = storage.load_library().unwrap();

    assert_eq!(report.library, expected);
    assert!(!report.recovered());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn save_leaves_no_tmp_file() {
    let root = temp_root("notmp");
    let storage = storage(&root);

    storage.save_library(&sample()).unwrap();

    let names: Vec<String> = fs::read_dir(storage.paths().data())
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.contains(&"library.json".to_string()));
    assert!(
        !names.iter().any(|name| name.ends_with(".tmp")),
        "实际：{names:?}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn save_overwrites_previous_content_completely() {
    let root = temp_root("overwrite");
    let storage = storage(&root);

    storage.save_library(&sample()).unwrap();

    let one = Library {
        version: LIBRARY_VERSION,
        books: vec![sample().books[0].clone()],
    };
    storage.save_library(&one).unwrap();

    let report = storage.load_library().unwrap();
    assert_eq!(
        report.library.books.len(),
        1,
        "旧内容必须被整份替换，不能残留"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn corrupt_file_is_quarantined_and_library_starts_empty() {
    let root = temp_root("corrupt");
    let storage = storage(&root);
    let path = storage.paths().library();
    let junk = "{ 这不是 json";
    fs::write(&path, junk).unwrap();

    let report = storage.load_library().unwrap();

    assert!(report.recovered(), "坏文件必须被隔离");
    assert!(report.library.is_empty());
    let backup = report.backup.expect("必须给出备份路径");
    assert_eq!(
        fs::read_to_string(&backup).unwrap(),
        junk,
        "备份必须是原始内容"
    );
    assert!(!path.exists(), "坏文件已被挪走，避免下次再炸");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn second_corruption_does_not_overwrite_the_first_backup() {
    let root = temp_root("twice");
    let storage = storage(&root);
    let path = storage.paths().library();

    fs::write(&path, "第一次坏").unwrap();
    let first = storage.load_library().unwrap().backup.unwrap();

    fs::write(&path, "第二次坏").unwrap();
    let second = storage.load_library().unwrap().backup.unwrap();

    assert_ne!(first, second, "两次备份不能互相覆盖");
    assert_eq!(fs::read_to_string(&first).unwrap(), "第一次坏");
    assert_eq!(fs::read_to_string(&second).unwrap(), "第二次坏");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn future_version_is_rejected_without_touching_the_file() {
    let root = temp_root("version");
    let storage = storage(&root);
    let path = storage.paths().library();
    let text = r#"{ "version": 99, "books": [] }"#;
    fs::write(&path, text).unwrap();

    let error = storage.load_library().unwrap_err();

    assert!(
        matches!(error, StoreError::UnsupportedVersion { version: 99, .. }),
        "版本超前必须明确拒绝，实际是 {error:?}"
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        text,
        "读不懂的新版本不能被我们改名或清空"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn missing_version_field_counts_as_corrupt() {
    let root = temp_root("noversion");
    let storage = storage(&root);
    let path = storage.paths().library();
    fs::write(&path, r#"{ "books": [] }"#).unwrap();

    let report = storage.load_library().unwrap();

    assert!(report.recovered(), "缺 version 视为损坏");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn book_order_survives_roundtrip() {
    let root = temp_root("order");
    let storage = storage(&root);

    storage.save_library(&sample()).unwrap();
    let report = storage.load_library().unwrap();

    let ids: Vec<&str> = report.library.books.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, vec!["b1", "b2"], "顺序是用户看到的顺序，不能乱");
    fs::remove_dir_all(&root).unwrap();
}
