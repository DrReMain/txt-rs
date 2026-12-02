pub struct ContentHasher {
    state: u64,
}

impl ContentHasher {
    /// FNV-1a 64的起始值，等于空输入的哈希
    pub const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    /// FNV 乘数，0x100000001b3
    pub const PRIME: u64 = 0x0000_0100_0000_01b3;

    pub fn new() -> Self {
        Self {
            state: Self::OFFSET_BASIS,
        }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        let mut state = self.state;
        for &byte in bytes {
            state ^= u64::from(byte);
            state = state.wrapping_mul(Self::PRIME);
        }
        self.state = state;
    }

    pub fn finish(&self) -> u64 {
        self.state
    }
}

impl Default for ContentHasher {
    fn default() -> Self {
        Self::new()
    }
}

pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut hasher = ContentHasher::new();
    hasher.update(bytes);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vectors() {
        assert_eq!(content_hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(content_hash(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(content_hash(b"abc"), 0xe71f_a219_0541_574b);
        assert_eq!(content_hash("中文章节".as_bytes()), 0x0e82_008d_1448_a60f);
    }

    #[test]
    fn empty_equals_offset_basis() {
        assert_eq!(content_hash(b""), ContentHasher::OFFSET_BASIS);
        assert_eq!(ContentHasher::new().finish(), ContentHasher::OFFSET_BASIS);
    }

    #[test]
    fn incremental_matches_one_shot() {
        let text = "第一章 开始\n正文正文正文\n第二章 继续\n".as_bytes();
        let expected = content_hash(text);

        let mut hasher = ContentHasher::new();
        hasher.update(&text[..5]);
        hasher.update(&[]);
        hasher.update(&text[5..20]);
        hasher.update(&text[20..]);

        assert_eq!(hasher.finish(), expected);
    }

    #[test]
    fn stable_across_calls() {
        let text = "同一份内容算两次".as_bytes();

        assert_eq!(content_hash(text), content_hash(text));
    }

    #[test]
    fn one_byte_change_changes_hash() {
        assert_ne!(content_hash(b"abc"), content_hash(b"abd"));
    }
}
