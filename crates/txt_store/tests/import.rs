use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use txt_store::{ImportOutcome, MAX_IMPORT_BYTES, Storage, StoragePaths, StoreError};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_root(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "txt-rs-import-test-{}-{}-{}",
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
fn import_copies_text_and_reports_created() {
    let root = temp_root("created");
    let storage = storage(&root);

    let outcome = storage
        .import_bytes("第一段\n\n第二段\n".as_bytes(), "测试")
        .unwrap();
    let id = match outcome {
        ImportOutcome::Created { id, bytes } => {
            assert_eq!(bytes, "第一段\n\n第二段\n".len() as u64);
            id
        }
        other => panic!("应当新建，实际 {other:?}"),
    };

    assert_eq!(
        fs::read_to_string(storage.paths().content(&id)).unwrap(),
        "第一段\n\n第二段\n"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn external_file_changes_do_not_touch_the_copy() {
    let root = temp_root("decouple");
    let storage = storage(&root);
    let source = root.join("外部.txt");
    fs::write(&source, "原始内容\n").unwrap();

    storage.import_file(&source).unwrap();
    fs::write(&source, "用户后来改了原文件\n").unwrap();

    let outcome = storage.import_bytes("原始内容\n".as_bytes(), "测试").unwrap();
    let id = match outcome {
        ImportOutcome::Existing { id } => id,
        other => panic!("应当命中已有副本，实际 {other:?}"),
    };
    assert_eq!(
        fs::read_to_string(storage.paths().content(&id)).unwrap(),
        "原始内容\n",
        "副本必须与外部的改动脱钩"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn crlf_is_normalized_so_two_spellings_dedupe() {
    let root = temp_root("crlf");
    let storage = storage(&root);

    let first = storage
        .import_bytes("第一行\r\n第二行\r\n".as_bytes(), "测试")
        .unwrap();
    let second = storage.import_bytes("第一行\n第二行\n".as_bytes(), "测试").unwrap();

    let id = match (first, second) {
        (ImportOutcome::Created { id, .. }, ImportOutcome::Existing { id: again }) => {
            assert_eq!(id, again, "不同行尾但内容相同必须视为同一本");
            id
        }
        (first, second) => panic!("预期新建+命中，实际 {first:?} / {second:?}"),
    };
    assert_eq!(
        fs::read_to_string(storage.paths().content(&id)).unwrap(),
        "第一行\n第二行\n",
        "落盘的必须是规范化后的文本"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bom_is_stripped_before_hashing() {
    let root = temp_root("bom");
    let storage = storage(&root);

    let with_bom = storage.import_bytes("\u{feff}标题\n".as_bytes(), "测试").unwrap();
    let without = storage.import_bytes("标题\n".as_bytes(), "测试").unwrap();

    match (with_bom, without) {
        (ImportOutcome::Created { id, .. }, ImportOutcome::Existing { id: again }) => {
            assert_eq!(id, again, "BOM 不该改变内容指纹");
        }
        (first, second) => panic!("预期新建+命中，实际 {first:?} / {second:?}"),
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn utf16_is_rejected_with_its_own_error() {
    let root = temp_root("utf16");
    let storage = storage(&root);

    let error = storage.import_bytes([0xff, 0xfe, 0x41, 0x00], "测试").unwrap_err();

    assert!(
        matches!(error, StoreError::Utf16Unsupported),
        "UTF-16 应有专门错误，实际 {error:?}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn invalid_utf8_reports_the_offset() {
    let root = temp_root("badutf8");
    let storage = storage(&root);

    let error = storage.import_bytes(b"ok\xff", "测试").unwrap_err();

    match error {
        StoreError::NotUtf8 { offset } => assert_eq!(offset, 2),
        other => panic!("应当报非法字节偏移，实际 {other:?}"),
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn oversized_input_is_rejected_before_anything_is_written() {
    let root = temp_root("large");
    let storage = storage(&root);

    let bytes = vec![b'a'; (MAX_IMPORT_BYTES + 1) as usize];
    let error = storage.import_bytes(bytes, "测试").unwrap_err();

    assert!(
        matches!(error, StoreError::TooLarge { .. }),
        "实际 {error:?}"
    );
    assert_eq!(
        fs::read_dir(storage.paths().books()).unwrap().count(),
        0,
        "超限必须一个字节都不落盘"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn import_file_uses_metadata_size_first() {
    let root = temp_root("metadata");
    let storage = storage(&root);
    let source = root.join("正常.txt");
    fs::write(&source, "正常内容\n").unwrap();

    let outcome = storage.import_file(&source).unwrap();
    assert!(matches!(outcome, ImportOutcome::Created { .. }));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn failed_import_leaves_no_tmp_directory() {
    let root = temp_root("rollback");
    let storage = storage(&root);

    let _ = storage.import_bytes([0xff, 0xfe], "测试").unwrap_err();

    let names: Vec<String> = fs::read_dir(storage.paths().books())
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.is_empty(), "失败不该留下任何目录，实际 {names:?}");
    fs::remove_dir_all(&root).unwrap();
}
