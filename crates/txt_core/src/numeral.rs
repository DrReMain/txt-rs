#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Number {
    pub value: u32,
    pub len: usize,
}

pub fn digit_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        '０'..='９' => Some(c as u32 - '０' as u32),
        '〇' | '零' => Some(0),
        '一' => Some(1),
        '二' | '两' => Some(2),
        '三' => Some(3),
        '四' => Some(4),
        '五' => Some(5),
        '六' => Some(6),
        '七' => Some(7),
        '八' => Some(8),
        '九' => Some(9),
        _ => None,
    }
}

fn unit_value(c: char) -> Option<u32> {
    match c {
        '十' => Some(10),
        '百' => Some(100),
        '千' => Some(1000),
        _ => None,
    }
}

/// 从字节串开头解析一个数，停在第一个非数字字符处。
///
/// 两种写法都支持：
/// - 位序列：`１２` / `12` / `一〇八` / `1〇8`，逐位左移拼接；
/// - 单位式：`十` / `十二` / `二十三` / `一百零三` / `一千零一十`，按 十/百/千 累加。
///   遇到溢出返回 `None`。
pub fn parse_number(text: &str) -> Option<Number> {
    let mut len = 0usize;
    let mut saw_char = false;
    let mut has_unit = false;

    let mut positional: Option<u32> = None;
    let mut total: u32 = 0;
    let mut pending: Option<u32> = None;

    for (index, ch) in text.char_indices() {
        if let Some(digit) = digit_value(ch) {
            if has_unit {
                pending = Some(digit);
            } else {
                positional = Some(
                    positional
                        .unwrap_or(0)
                        .checked_mul(10)?
                        .checked_add(digit)?,
                );
            }

            saw_char = true;
            len = index + ch.len_utf8();
            continue;
        }

        if let Some(unit) = unit_value(ch) {
            if !has_unit {
                pending = positional.take();
                has_unit = true;
            }

            let base = pending.take().unwrap_or(1);
            total = total.checked_add(base.checked_mul(unit)?)?;

            saw_char = true;
            len = index + ch.len_utf8();
            continue;
        }

        break;
    }

    if !saw_char {
        return None;
    }

    let value = if has_unit {
        total.checked_add(pending.unwrap_or(0))?
    } else {
        positional?
    };

    Some(Number { value, len })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Option<u32> {
        parse_number(text).map(|n| n.value)
    }

    #[test]
    fn single_digits() {
        assert_eq!(parse("一"), Some(1));
        assert_eq!(parse("九"), Some(9));
        assert_eq!(parse("两"), Some(2));
        assert_eq!(parse("〇"), Some(0));
        assert_eq!(parse("零"), Some(0));
    }

    #[test]
    fn arabic_and_fullwidth() {
        assert_eq!(parse("1"), Some(1));
        assert_eq!(parse("12"), Some(12));
        assert_eq!(parse("１２"), Some(12));
    }

    #[test]
    fn unit_style() {
        assert_eq!(parse("十"), Some(10));
        assert_eq!(parse("十二"), Some(12));
        assert_eq!(parse("二十"), Some(20));
        assert_eq!(parse("二十三"), Some(23));
        assert_eq!(parse("一百"), Some(100));
        assert_eq!(parse("一百二十三"), Some(123));
        assert_eq!(parse("一百零三"), Some(103));
        assert_eq!(parse("一千零一十"), Some(1010));
        assert_eq!(parse("两千"), Some(2000));
    }

    #[test]
    fn positional_style() {
        assert_eq!(parse("一〇八"), Some(108));
        assert_eq!(parse("1〇8"), Some(108));
        assert_eq!(parse("九九"), Some(99));
    }

    #[test]
    fn stops_at_non_number() {
        let n = parse_number("一章").expect("应解析出 1");

        assert_eq!(n.value, 1);
        assert_eq!(n.len, '一'.len_utf8());
    }

    #[test]
    fn no_number_returns_none() {
        assert_eq!(parse_number("第"), None);
        assert_eq!(parse_number("章"), None);
        assert_eq!(parse_number(""), None);
    }

    #[test]
    fn overflow_returns_none() {
        assert_eq!(parse("9999999999"), None);
        assert_eq!(parse("九千九百九十九"), Some(9999));
    }
}
