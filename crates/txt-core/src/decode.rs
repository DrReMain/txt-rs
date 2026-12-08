use encoding_rs::{GB18030, UTF_16BE, UTF_16LE};

// 一份 txt 的原始字节 → 可以切章的字符串
//
// 国内 txt 站导出的文件三种编码最常见：UTF-8（有时带 BOM）、UTF-16（带 BOM）、GBK/GB18030。
// 探测顺序是"能证明的先判，剩下的一律按 GB18030 兜底"：GB18030 是 GBK 的超集，
// 用它对 GBK 文本解码是正确的，反过来不成立。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Gb18030,
}

impl SourceEncoding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16LE",
            Self::Utf16Be => "UTF-16BE",
            Self::Gb18030 => "GB18030",
        }
    }
}

// 解码结果。`lossy` 为真说明原文里有这一步解不出来的字节（已经换成 U+FFFD），
// 界面要不要提示由调用方决定，数据层只如实报告
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    pub encoding: SourceEncoding,
    pub lossy: bool,
}

pub fn decode(bytes: &[u8]) -> Decoded {
    // BOM 是唯一"能证明编码"的信号：UTF-16 的 BOM 不会和合法 UTF-8 撞车
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return from_utf8(rest, SourceEncoding::Utf8, false);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_with(UTF_16LE, rest, SourceEncoding::Utf16Le);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_with(UTF_16BE, rest, SourceEncoding::Utf16Be);
    }

    // 没有 BOM：先按 UTF-8 严格校验，失败才当 GB18030。
    // 注意不能用 `from_utf8_lossy` 判——它对任何字节都"成功"，于是 GBK 文本会被静默解成一片乱码
    match core::str::from_utf8(bytes) {
        Ok(text) => Decoded {
            text: text.to_owned(),
            encoding: SourceEncoding::Utf8,
            lossy: false,
        },
        Err(_) => decode_with(GB18030, bytes, SourceEncoding::Gb18030),
    }
}

fn from_utf8(bytes: &[u8], encoding: SourceEncoding, lossy: bool) -> Decoded {
    Decoded {
        text: String::from_utf8_lossy(bytes).into_owned(),
        encoding,
        lossy,
    }
}

fn decode_with(
    encoding: &'static encoding_rs::Encoding,
    bytes: &[u8],
    label: SourceEncoding,
) -> Decoded {
    let (text, had_errors) = encoding.decode_without_bom_handling(bytes);
    Decoded {
        text: text.into_owned(),
        encoding: label,
        lossy: had_errors,
    }
}

// 换行统一成 `\n`：切章与段落都按行做，`\r\n` 留在正文里会变成行尾的隐形字符
pub fn normalize_breaks(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_owned();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_utf8_needs_no_detection() {
        let decoded = decode("第一回 甲\n正文\n".as_bytes());

        assert_eq!(decoded.encoding, SourceEncoding::Utf8);
        assert!(!decoded.lossy, "合法 UTF-8 不该被判成有损");
        assert_eq!(decoded.text, "第一回 甲\n正文\n");
    }

    #[test]
    fn utf8_bom_is_stripped() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("第一回 甲\n".as_bytes());

        let decoded = decode(&bytes);
        assert_eq!(decoded.encoding, SourceEncoding::Utf8);
        assert_eq!(decoded.text, "第一回 甲\n", "BOM 不该留在正文里");
    }

    // 这是最容易错的那条：GBK 文本里每个汉字都不是合法 UTF-8 序列，
    // 但如果用 `from_utf8_lossy` 去判，它会"成功"并解出一堆 U+FFFD
    #[test]
    fn gbk_is_decoded_instead_of_mangled() {
        let text = "第一回 甲\n林风笑着低下头。\n";
        let (bytes, _, _) = GB18030.encode(text);

        let decoded = decode(&bytes);
        assert_eq!(decoded.encoding, SourceEncoding::Gb18030);
        assert_eq!(decoded.text, text);
        assert!(!decoded.lossy);
    }

    #[test]
    fn utf16_is_recognized_by_bom() {
        // 手动拼 UTF-16 字节：`encode` 对 UTF-16 的 BOM 处理不好预期，测试里不依赖它
        let text = "第一回 甲\n正文\n";
        let units: Vec<u16> = text.chars().map(|ch| ch as u16).collect();
        for (label, bom, bytes) in [
            (
                SourceEncoding::Utf16Le,
                [0xFF, 0xFE],
                units
                    .iter()
                    .flat_map(|unit| unit.to_le_bytes())
                    .collect::<Vec<u8>>(),
            ),
            (
                SourceEncoding::Utf16Be,
                [0xFE, 0xFF],
                units
                    .iter()
                    .flat_map(|unit| unit.to_be_bytes())
                    .collect::<Vec<u8>>(),
            ),
        ] {
            let mut all = bom.to_vec();
            all.extend_from_slice(&bytes);

            let decoded = decode(&all);
            assert_eq!(decoded.encoding, label);
            assert_eq!(decoded.text, text, "BOM 由解码器自己吃掉");
        }
    }

    // 真正的坏字节（GB18030 里也没定义的序列）不该炸，只该被标成有损
    #[test]
    fn undecodable_bytes_are_lossy_not_fatal() {
        let decoded = decode(&[0xFF, 0x00, 0xFF, 0x00, 0x80]);

        assert!(decoded.lossy, "坏字节要报告出来");
        assert!(!decoded.text.is_empty());
    }

    #[test]
    fn empty_input_decodes_to_empty() {
        let decoded = decode(&[]);

        assert_eq!(decoded.encoding, SourceEncoding::Utf8);
        assert!(decoded.text.is_empty());
        assert!(!decoded.lossy);
    }

    #[test]
    fn breaks_are_normalized() {
        assert_eq!(normalize_breaks("一\r\n二\r三\n四"), "一\n二\n三\n四");
        assert_eq!(normalize_breaks("一\n二"), "一\n二");
    }
}
