use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use txt_core::{Book, BookError, SourceEncoding, decode, normalize_breaks};

// 一次导入的产物：切好章的书 + 当初用的是哪种编码（用于给用户一句回执）
pub struct Imported {
    pub book: Book,
    pub encoding: SourceEncoding,
    pub lossy: bool,
}

// 导入失败只有四种，而且都要能说清"哪个文件、为什么"
#[derive(Debug)]
pub enum ImportError {
    Read { path: PathBuf, message: String },
    Empty { path: PathBuf },
    TooLarge { path: PathBuf, message: String },
    Unsupported,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, message } => write!(f, "读不了 {}：{message}", name_of(path)),
            Self::Empty { path } => write!(f, "{} 是空文件", name_of(path)),
            Self::TooLarge { path, message } => write!(f, "{} 太大：{message}", name_of(path)),
            Self::Unsupported => f.write_str("当前平台不支持文件选择"),
        }
    }
}

impl ImportError {
    pub fn is_unsupported(&self) -> bool {
        matches!(self, Self::Unsupported)
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

// 一批路径 → 一批书 + 一批错误。
// 放在一个函数里，是为了让"读盘 + 解码 + 切章"整段能在后台线程跑完再回主线程
pub fn read_many(paths: Vec<PathBuf>) -> (Vec<Imported>, Vec<ImportError>) {
    let mut loaded = Vec::new();
    let mut failed = Vec::new();
    for path in paths {
        match read_txt(&path) {
            Ok(imported) => loaded.push(imported),
            Err(err) => failed.push(err),
        }
    }
    (loaded, failed)
}

// 选中的路径 → 能进书库的书。
//
// 顺序是"读字节 → 探编码 → 统一换行 → 切章"，每一步都可能失败，
// 失败一律返回 `Err`，不让一个坏文件把界面搞崩。
pub fn read_txt(path: &Path) -> Result<Imported, ImportError> {
    let bytes = std::fs::read(path).map_err(|err| read_error(path, err))?;
    if bytes.is_empty() {
        return Err(ImportError::Empty {
            path: path.to_path_buf(),
        });
    }

    let decoded = decode(&bytes);
    let text = normalize_breaks(&decoded.text);
    // 书名取文件名（去掉扩展名）：txt 里通常没有单独的书名行
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "未命名".to_owned());

    let book = Book::try_new(title, text).map_err(|err| too_large(path, err))?;
    Ok(Imported {
        book,
        encoding: decoded.encoding,
        lossy: decoded.lossy,
    })
}

// 读盘失败里最常见的是权限与"选了个目录"，原始信息都想给用户看
fn read_error(path: &Path, err: io::Error) -> ImportError {
    // 权限错误在 wasm 上表现为 "operation not supported"，如实转述即可
    ImportError::Read {
        path: path.to_path_buf(),
        message: err.to_string(),
    }
}

fn too_large(path: &Path, err: BookError) -> ImportError {
    ImportError::TooLarge {
        path: path.to_path_buf(),
        message: err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 测试里要造 GBK 字节，才需要这个 crate 的编码器（非测试代码只用 core 的 decode）
    use encoding_rs::GB18030;

    // 测试用临时文件：落在临时目录下的一个专用子目录里，文件名保持原样（书名取自它）
    struct Temp(PathBuf);

    impl Temp {
        fn write(name: &str, bytes: &[u8]) -> Self {
            let dir = std::env::temp_dir().join("txt-rs-import");
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join(name);
            let _ = std::fs::remove_file(&path);
            std::fs::write(&path, bytes).expect("临时文件要能写");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn title_comes_from_the_file_name() {
        let file = Temp::write("书名测试.txt", "第一章 甲\n正文\n".as_bytes());
        let imported = read_txt(file.path()).expect("这个文件应该能导入");

        assert_eq!(imported.book.title(), "书名测试");
        assert_eq!(imported.encoding, SourceEncoding::Utf8);
        assert_eq!(imported.book.chapter_count(), 1);
    }

    #[test]
    fn gbk_file_is_imported_without_mojibake() {
        let text = "第一章 甲\n他在灯下读了一页书。\n第二章 乙\n又是一页。\n";
        let (bytes, _, _) = GB18030.encode(text);
        let file = Temp::write("gbk书.txt", &bytes);

        let imported = read_txt(file.path()).expect("GBK 也要能导入");
        assert_eq!(imported.encoding, SourceEncoding::Gb18030);
        assert_eq!(imported.book.title(), "gbk书");
        assert_eq!(imported.book.chapter_text(1), Some("他在灯下读了一页书。"));
    }

    // Windows 上导出的 txt 十有八九是 CRLF；不统一掉，段落切分会多出空行
    #[test]
    fn crlf_is_normalized_before_splitting() {
        let file = Temp::write(
            "crlf.txt",
            "第一章 甲\r\n第一段。\r\n\r\n第二段。\r\n".as_bytes(),
        );
        let imported = read_txt(file.path()).expect("CRLF 也要能导入");

        assert_eq!(imported.book.paragraphs(1), vec!["第一段。", "第二段。"]);
        assert!(!imported.book.text().contains('\r'), "正文里不该再有 \\r");
    }

    #[test]
    fn empty_file_is_reported_not_imported() {
        let file = Temp::write("空的.txt", b"");

        assert!(matches!(
            read_txt(file.path()),
            Err(ImportError::Empty { .. })
        ));
    }

    #[test]
    fn missing_file_is_an_error_a_user_can_read() {
        let missing = std::env::temp_dir().join("txt-rs-不存在的文件.txt");
        let _ = std::fs::remove_file(&missing);

        let error = read_txt(&missing).err().expect("不存在的文件必须报错");
        assert!(matches!(error, ImportError::Read { .. }));
        assert!(error.to_string().contains("读不了"), "{error}");
    }
}
