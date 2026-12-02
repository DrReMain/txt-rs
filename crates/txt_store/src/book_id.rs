/// 书 id：由"内容指纹 + 规范化后的字节数"派生。
///
/// 只含 `0-9a-f` 与一个分隔 `-`，长度固定可预测，因此可以安全拼进路径。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BookId(String);

impl BookId {
    pub fn derive(content_hash: u64, bytes: u64) -> Self {
        Self(format!("{content_hash:016x}-{bytes:x}"))
    }

    /// 从清单里读回来的 id 必须过这一关，否则 `../` 就能爬出数据根。
    pub fn parse(text: &str) -> Option<Self> {
        let (hash, bytes) = text.split_once('-')?;
        if hash.len() != 16 || bytes.is_empty() || bytes.len() > 16 {
            return None;
        }
        if !hash
            .bytes()
            .chain(bytes.bytes())
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return None;
        }
        Some(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derive_is_fixed_shape() {
        let id = BookId::derive(0xdead_beef, 1234);

        assert_eq!(id.as_str(), "00000000deadbeef-4d2");
        assert_eq!(id.as_str().len(), 16 + 1 + 3);
    }

    #[test]
    fn roundtrip_through_parse() {
        let id = BookId::derive(0x0f0f_0f0f_0f0f_0f0f, 0x1_0000);

        assert_eq!(BookId::parse(id.as_str()).unwrap(), id);
    }

    #[test]
    fn traversal_is_rejected() {
        for bad in [
            "../../etc",
            "b1",
            "00000000deadbeef",
            "00000000deadbeef-",
            "-1",
            "zzzz",
        ] {
            assert!(BookId::parse(bad).is_none(), "{bad} 不该被接受");
        }
    }

    #[test]
    fn uppercase_hex_is_rejected_to_keep_one_canonical_form() {
        assert!(BookId::parse("00000000DEADBEEF-1").is_none());
    }
}
