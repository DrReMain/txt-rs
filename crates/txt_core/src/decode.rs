use core::str;

use thiserror::Error;

/// UTF-8 BOM，只出现在文件最开头
const UTF8_BOM: &[u8] = b"\xef\xbb\xbf";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DecodeError {
    #[error("第 {offset} 字节处出现非法 UTF-8 字节")]
    InvalidByte { offset: usize },

    #[error("第 {offset} 字节起内容被截断，UTF-8 序列不完整")]
    Truncated { offset: usize },

    #[error("这是 UTF-16 编码的文件（检测到 BOM），暂只支持 UTF-8")]
    Utf16,
}

pub fn decode(bytes: &[u8]) -> Result<&str, DecodeError> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        return Err(DecodeError::Utf16);
    }

    let body = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);

    str::from_utf8(body).map_err(|err| match err.error_len() {
        Some(_) => DecodeError::InvalidByte {
            offset: err.valid_up_to(),
        },
        None => DecodeError::Truncated {
            offset: err.valid_up_to(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_passes_through() {
        assert_eq!(decode("第一章 开始".as_bytes()), Ok("第一章 开始"));
    }

    #[test]
    fn empty_input_is_empty_text() {
        assert_eq!(decode(b""), Ok(""));
    }

    #[test]
    fn leading_bom_is_stripped() {
        let bytes = b"\xef\xbb\xbf\xe6\xad\xa3\xe6\x96\x87";

        assert_eq!(decode(bytes), Ok("正文"));
    }

    #[test]
    fn bom_in_the_middle_is_kept_as_text() {
        let bytes = b"ab\xef\xbb\xbfcd";

        assert_eq!(decode(bytes), Ok("ab\u{feff}cd"));
    }

    #[test]
    fn invalid_byte_reports_offset() {
        let bytes = b"\xe6\xad\xa3\x80";

        assert_eq!(decode(bytes), Err(DecodeError::InvalidByte { offset: 3 }));
    }

    #[test]
    fn truncated_sequence_reports_offset() {
        assert_eq!(
            decode(b"\xe4\xb8"),
            Err(DecodeError::Truncated { offset: 0 })
        );
    }

    #[test]
    fn utf16_is_rejected_by_bom() {
        assert_eq!(decode(b"\xff\xfehello"), Err(DecodeError::Utf16));
        assert_eq!(decode(b"\xfe\xffhello"), Err(DecodeError::Utf16));
    }

    #[test]
    fn offset_is_relative_to_stripped_body() {
        let bytes = b"\xef\xbb\xbf\x80";

        assert_eq!(decode(bytes), Err(DecodeError::InvalidByte { offset: 0 }));
    }
}
