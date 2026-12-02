/// 一行文本的“事实”，由 `lines` 迭代器逐个产出，不存储
///
/// 只记录定位信息（`start` / `len`）与原始切片，其余判断都是方法，按需计算
/// 绝大多数行根本不是候选标题，没必要为它们预先算字符数、首尾字符。
#[derive(Debug, Clone, Copy)]
pub struct LineFacts<'a> {
    /// 行首在全文中的字节偏移（含缩进空白）
    pub start: usize,
    /// 整行字节数，不含行尾换行符
    pub len: usize,
    /// 原文整行（含缩进与行尾空白）
    pub text: &'a str,
    /// 去掉首尾空白后的行内容
    pub trimmed: &'a str,
}

impl<'a> LineFacts<'a> {
    pub fn is_blank(self) -> bool {
        self.trimmed.is_empty()
    }

    pub fn char_count(self) -> usize {
        self.trimmed.chars().count()
    }

    /// 行首是否为引号，对话体（“......”）的强信号
    pub fn starts_with_quote(self) -> bool {
        matches!(
            self.trimmed.chars().next(),
            Some('"') | Some('“') | Some('「') | Some('『') | Some('\'')
        )
    }

    /// 行尾是否句末标点。注意：标题里出现`？``！`是真实存在的
    /// 这个事实只用于给“没有强前缀证据”的行降权，不单独否决
    pub fn ends_with_sentence_punct(self) -> bool {
        matches!(
            self.trimmed.chars().next_back(),
            Some('。') | Some('！') | Some('？') | Some('…') | Some('；')
        )
    }

    /// 行尾是否为数字，页码 / 行号嫌疑
    pub fn ends_with_digit(self) -> bool {
        self.trimmed
            .chars()
            .next_back()
            .is_some_and(numeral_digit)
    }
}

fn numeral_digit(c: char) -> bool {
    c.is_ascii_digit() || ('０'..='９').contains(&c)
}

/// 按行切分的迭代器。支持 `\n` `\r\n` `\r` 三种行尾
pub struct Lines<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Lines<'a> {
    pub fn new(text: &'a str) -> Lines<'a> {
        Lines { text, pos: 0 }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = LineFacts<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.text.len() {
            return None;
        }

        let start = self.pos;
        let rest = &self.text[start..];

        let (line, consumed) = match rest.find(['\n', '\r']) {
            Some(index) => {
                let bytes = rest.as_bytes();
                let is_crlf = bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n');
                let consumed = if is_crlf { index + 2 } else { index + 1 };
                (&rest[..index], consumed)
            }
            None => (rest, rest.len()),
        };

        self.pos += consumed;

        Some(LineFacts {
            start,
            len: line.len(),
            text: line,
            trimmed: line.trim(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<LineFacts<'_>> {
        Lines::new(text).collect()
    }

    #[test]
    fn splits_lf_and_crlf_and_cr() {
        assert_eq!(all("a\nb").len(), 2);
        assert_eq!(all("a\r\nb\r\n").len(), 2);
        assert_eq!(all("a\rb").len(), 2);
        assert_eq!(all("a\n").len(), 1);

        let lines = all("ab\r\ncd");
        assert_eq!(lines[0].len, 2);
        assert_eq!(lines[1].start, 4);
        assert_eq!(lines[1].trimmed, "cd");
    }

    #[test]
    fn keeps_indent_in_text_but_trims_trimmed() {
        let lines = all("  第1章 标题  \n");
        assert_eq!(lines[0].text, "  第1章 标题  ");
        assert_eq!(lines[0].trimmed, "第1章 标题");
        assert_eq!(lines[0].char_count(), 6);
    }

    #[test]
    fn blank_and_quote_and_digit_facts() {
        let lines = all("\n   \n“你好”\n123\n结束。");

        assert!(lines[0].is_blank());
        assert!(lines[1].is_blank());
        assert!(lines[2].starts_with_quote());
        assert!(lines[3].ends_with_digit());
        assert!(lines[4].ends_with_sentence_punct());
        assert!(!lines[4].ends_with_digit());
    }

    #[test]
    fn empty_input_yields_nothing() {
        assert_eq!(Lines::new("").count(), 0);
    }
}
