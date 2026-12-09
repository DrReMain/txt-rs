//! 字节 → 文本。中文 txt 的现实情况：UTF-8 / GBK(GB18030) / UTF-16 各占一部分，
//! 所以这里用 BOM 优先、UTF-8 严格校验、再退化到 GB18030 / Big5 的顺序。
//!
//! 不用 ICU、不猜语言，只保证「绝大多数中文 txt 能读出来」。

use crate::domain::DocumentError;

/// 实际解码用的编码。展示给用户看（状态栏 / 诊断信息）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Gbk,
    Big5,
}

impl Encoding {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 (BOM)",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Gbk => "GB18030 / GBK",
            Self::Big5 => "Big5",
        }
    }
}

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
const UTF16LE_BOM: &[u8] = &[0xFF, 0xFE];
const UTF16BE_BOM: &[u8] = &[0xFE, 0xFF];

pub(crate) fn decode(bytes: &[u8]) -> Result<(String, Encoding), DocumentError> {
    if bytes.is_empty() {
        return Err(DocumentError::Empty);
    }

    if let Some(rest) = bytes.strip_prefix(UTF8_BOM) {
        let text = std::str::from_utf8(rest).map_err(|_| DocumentError::BadUtf8)?;
        return Ok((text.to_owned(), Encoding::Utf8Bom));
    }
    if let Some(rest) = bytes.strip_prefix(UTF16LE_BOM) {
        let (text, _, _) = encoding_rs::UTF_16LE.decode(rest);
        return Ok((text.into_owned(), Encoding::Utf16Le));
    }
    if let Some(rest) = bytes.strip_prefix(UTF16BE_BOM) {
        let (text, _, _) = encoding_rs::UTF_16BE.decode(rest);
        return Ok((text.into_owned(), Encoding::Utf16Be));
    }

    // 无 BOM 时先试严格 UTF-8：合法就一步到位，不会有误判
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok((text.to_owned(), Encoding::Utf8));
    }

    // 中文 txt 绝大多数是 GBK 系（GB18030 是它的超集）
    let (text, _, had_errors) = encoding_rs::GB18030.decode(bytes);
    if !had_errors {
        return Ok((text.into_owned(), Encoding::Gbk));
    }

    // 繁体 txt 常见 Big5
    let (text, _, had_errors) = encoding_rs::BIG5.decode(bytes);
    if !had_errors {
        return Ok((text.into_owned(), Encoding::Big5));
    }

    // 两种都解不干净：按 GB18030 出结果（有损），至少不会让用户打不开文件
    let (text, _, _) = encoding_rs::GB18030.decode(bytes);
    Ok((text.into_owned(), Encoding::Gbk))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_utf8_without_bom() {
        let (text, encoding) = decode("第一章 起点\n正文".as_bytes()).unwrap();
        assert_eq!(encoding, Encoding::Utf8);
        assert!(text.starts_with("第一章"));
    }

    #[test]
    fn utf8_with_bom_is_stripped() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("你好".as_bytes());
        let (text, encoding) = decode(&bytes).unwrap();
        assert_eq!(encoding, Encoding::Utf8Bom);
        assert_eq!(text, "你好");
    }

    #[test]
    fn gbk_is_detected() {
        // "中文" 的 GBK 编码：中 = D6 D0，文 = CE C4
        let (text, encoding) = decode(&[0xD6, 0xD0, 0xCE, 0xC4]).unwrap();
        assert_eq!(encoding, Encoding::Gbk);
        assert_eq!(text, "中文");
    }

    #[test]
    fn empty_input_is_an_error() {
        assert!(matches!(decode(&[]), Err(DocumentError::Empty)));
    }
}
