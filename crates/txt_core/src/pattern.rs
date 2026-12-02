use crate::fallback::DEFAULT_CHUNK_BYTES;
use crate::line::LineFacts;
use crate::numeral::parse_number;

/// 折章参数
#[derive(Debug, Clone, Copy)]
pub struct SplitRules {
    /// 整行字符上限，超过就不可能是标题
    pub max_line_chars: usize,
    /// 标题正文（去掉“第x章"之后）的字符上限
    pub max_title_chars: usize,
    /// 全书都找不到标题时，兜底按多少字节切一块
    pub fallback_chunk_bytes: usize,
}

impl Default for SplitRules {
    fn default() -> Self {
        Self {
            max_line_chars: 60,
            max_title_chars: 40,
            fallback_chunk_bytes: DEFAULT_CHUNK_BYTES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Separator {
    Tight,
    Space,
    Tab,
    Colon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unit {
    Zhang,
    Jie,
    Hui,
    Juan,
    Pian,
}

impl Unit {
    fn from_char(c: char) -> Option<Unit> {
        match c {
            '章' => Some(Unit::Zhang),
            '节' => Some(Unit::Jie),
            '回' => Some(Unit::Hui),
            '卷' => Some(Unit::Juan),
            '篇' => Some(Unit::Pian),
            _ => None,
        }
    }
}

/// 一行的标题判定结果
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    /// 分隔形态，只供统计与诊断
    pub pattern: Separator,
    /// 解析出的章号，只用于诊断，不参与判定
    pub number: u32,
    /// 单位字，只用于诊断
    pub unit: Unit,
    /// `第x章` 之后的标题正文（已去首尾空白），可能为空
    pub title: &'a str,
    /// 标题字符数，供后续合并/打分使用
    pub title_chars: usize,
}

/// 跳过行首空白（半角空格、全角空格、tab）。有些 txt 写成 `第 12 章`
fn skip_blanks(text: &str) -> &str {
    text.trim_start_matches([' ', '\t', '\u{3000}'])
}

fn is_separator_char(c: char) -> bool {
    matches!(c, '\t' | ' ' | '\u{3000}' | ':' | '：')
}

/// 判断一行是不是“第X章”式标题。
///
/// 判定顺序：剥 `第` → 解析数字（`numeral::parse_number`）→ 必须紧跟单位字 → 看尾巴分隔形式。
/// 任何一步失败都返回 `None`，不做“猜”。
pub fn detect<'a>(line: &LineFacts<'a>, rules: &SplitRules) -> Option<Candidate<'a>> {
    let body = line.trimmed;
    if line.char_count() > rules.max_line_chars {
        return None;
    }

    let rest = skip_blanks(body.strip_prefix('第')?);

    let number = parse_number(rest)?;
    let after_number = skip_blanks(&rest[number.len..]);

    let unit_char = after_number.chars().next()?;
    let unit = Unit::from_char(unit_char)?;

    let tail = &after_number[unit_char.len_utf8()..];
    let first = tail.chars().next();

    let pattern = match first {
        None => Separator::Tight,
        Some('\t') => Separator::Tab,
        Some(' ') | Some('\u{3000}') => Separator::Space,
        Some(':') | Some('：') => Separator::Colon,
        Some(_) => Separator::Tight,
    };

    let title = match first {
        Some(c) if is_separator_char(c) => &tail[c.len_utf8()..],
        _ => tail,
    }
    .trim();

    if title.chars().count() > rules.max_title_chars {
        return None;
    }

    if line.starts_with_quote() {
        return None;
    }

    if title.ends_with('。') || title.ends_with('…') {
        return None;
    }

    Some(Candidate {
        pattern,
        number: number.value,
        unit,
        title,
        title_chars: title.chars().count(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::Lines;

    fn one(text: &str) -> Option<Candidate<'_>> {
        let line: Vec<_> = Lines::new(text).collect();
        detect(&line[0], &SplitRules::default())
    }

    #[test]
    fn tight_style_without_separator() {
        let c = one("第1章校花的表白").expect("应为候选");

        assert_eq!(c.pattern, Separator::Tight);
        assert_eq!(c.number, 1);
        assert_eq!(c.unit, Unit::Zhang);
        assert_eq!(c.title, "校花的表白");
    }

    #[test]
    fn tab_space_colon_styles() {
        assert_eq!(
            one("第1章\t系统里进脏东西了？").unwrap().pattern,
            Separator::Tab
        );
        assert_eq!(one("第 12 章 空白").unwrap().pattern, Separator::Space);
        assert_eq!(one("第1章：爱支付").unwrap().pattern, Separator::Colon);
        assert_eq!(
            one("第2章：支付方式：舌吻一分钟").unwrap().title,
            "支付方式：舌吻一分钟"
        );
    }

    #[test]
    fn chinese_numerals_and_units() {
        let c = one("第一百零三章 归来").expect("应为候选");

        assert_eq!(c.number, 103);
        assert_eq!(one("第一二〇回 尾声").unwrap().unit, Unit::Hui);
        assert_eq!(one("第三卷 风起").unwrap().unit, Unit::Juan);
    }

    #[test]
    fn bare_heading_has_empty_title() {
        let c = one("第1章").expect("应为候选");

        assert_eq!(c.title, "");
        assert_eq!(c.title_chars, 0);
    }

    #[test]
    fn rejects_non_headings() {
        assert!(one("他走进门，看见第1章的书").is_none());
        assert!(one("第1章校花的表白，他很喜欢。").is_none());
        assert!(one("“第1章”").is_none());
        assert!(one("第1集 前传").is_none());
        assert!(one("第1章").is_some());
    }

    #[test]
    fn rejects_too_long_title() {
        let long = format!("第1章{}", "啊".repeat(41));

        assert!(one(&long).is_none());
    }
}
