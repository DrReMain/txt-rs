use std::collections::BTreeMap;

use crate::line::Lines;
use crate::pattern::{Separator, SplitRules, Unit, detect};

/// 一条通过前缀判定的标题行，带着它在全文里的位置
#[derive(Debug, Clone, Copy)]
pub struct Heading<'a> {
    /// 行序号（从0起），用于“前 N 行”这类判断与诊断
    pub line_index: usize,
    /// 行首字节偏移（含缩进）
    pub start: usize,
    /// 行尾字节偏移（不含换行），切片范围用 `start..end`
    pub end: usize,
    pub number: u32,
    pub unit: Unit,
    pub pattern: Separator,
    pub title: &'a str,
    pub title_chars: usize,
}

/// 单遍扫描：产出候选，同时数出行数
pub fn scan<'a>(text: &'a str, rules: &SplitRules) -> (Vec<Heading<'a>>, usize) {
    let mut headings = Vec::new();
    let mut total_lines = 0usize;

    for (line_index, line) in Lines::new(text).enumerate() {
        total_lines = line_index + 1;

        let Some(c) = detect(&line, rules) else {
            continue;
        };

        headings.push(Heading {
            line_index,
            start: line.start,
            end: line.start + line.len,
            number: c.number,
            unit: c.unit,
            pattern: c.pattern,
            title: c.title,
            title_chars: c.title_chars,
        });
    }

    (headings, total_lines)
}

#[derive(Debug, Default)]
pub struct Stats {
    pub total_lines: usize,
    pub headings: usize,
    pub empty_titles: usize,
    pub by_separator: BTreeMap<Separator, usize>,
    pub by_unit: BTreeMap<Unit, usize>,
    pub numbers: Vec<u32>,
}

impl Stats {
    pub fn collect(headings: &[Heading], total_lines: usize) -> Stats {
        let mut stats = Stats {
            total_lines,
            headings: headings.len(),
            ..Stats::default()
        };

        for heading in headings {
            if heading.title.is_empty() {
                stats.empty_titles += 1;
            }
            *stats.by_separator.entry(heading.pattern).or_default() += 1;
            *stats.by_unit.entry(heading.unit).or_default() += 1;
            stats.numbers.push(heading.number);
        }

        stats
    }

    pub fn max_number(&self) -> u32 {
        self.numbers.iter().copied().max().unwrap_or(0)
    }

    /// 出现过不止一次的章号有多少个（重复粘贴、“目录+正文”各一遍）
    pub fn duplicated_numbers(&self) -> usize {
        let mut sorted = self.numbers.clone();
        sorted.sort_unstable();
        let mut count = 0;
        let mut index = 0;
        while index + 1 < sorted.len() {
            if sorted[index] == sorted[index + 1] {
                count += 1;
                while index + 1 < sorted.len() && sorted[index] == sorted[index + 1] {
                    index += 1;
                }
            }
            index += 1;
        }
        count
    }

    /// `1..=max` 里从没出现过的章号数量。只做诊断：缺口是合法输入
    pub fn missing_below_max(&self) -> usize {
        let max = self.max_number() as usize;
        let mut present = vec![false; max + 1];
        for &n in &self.numbers {
            if (n as usize) < present.len() {
                present[n as usize] = true;
            }
        }
        (1..=max).filter(|n| !present[*n]).count()
    }

    pub fn average_title_chars(&self, headings: &[Heading]) -> f64 {
        if headings.is_empty() {
            return 0.0;
        }
        let sum: usize = headings.iter().map(|h| h.title_chars).sum();
        sum as f64 / headings.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOK: &str = "第1章 甲\n正文\n第2章\n第2章 乙\n第5章 戊\n";

    #[test]
    fn scan_finds_headings_and_counts_lines() {
        let rules = SplitRules::default();
        let (headings, lines) = scan(BOOK, &rules);

        assert_eq!(lines, 5);
        assert_eq!(headings.len(), 4);
        assert_eq!(headings[0].line_index, 0);
        assert_eq!(headings[0].end, "第1章 甲".len());
        assert_eq!(headings[1].title, "");

        let slice = &BOOK[headings[1].start..headings[1].end];
        assert_eq!(slice, "第2章");
    }

    #[test]
    fn stats_counts_separators_units_and_empty_titles() {
        let rules = SplitRules::default();
        let (headings, lines) = scan(BOOK, &rules);
        let stats = Stats::collect(&headings, lines);

        assert_eq!(stats.headings, 4);
        assert_eq!(stats.empty_titles, 1);
        assert_eq!(stats.by_separator[&Separator::Space], 3);
        assert_eq!(stats.by_separator[&Separator::Tight], 1);
        assert_eq!(stats.by_unit[&Unit::Zhang], 4);
    }

    #[test]
    fn duplicated_and_missing_numbers_are_diagnostics_only() {
        let rules = SplitRules::default();
        let (headings, lines) = scan(BOOK, &rules);
        let stats = Stats::collect(&headings, lines);

        assert_eq!(stats.max_number(), 5);
        assert_eq!(stats.duplicated_numbers(), 1);
        assert_eq!(stats.missing_below_max(), 2);
    }

    #[test]
    fn numbers_allow_gaps_and_backward_jumps() {
        let rules = SplitRules::default();
        let (headings, lines) = scan("第700章 甲\n第3章 乙\n", &rules);
        let stats = Stats::collect(&headings, lines);

        assert_eq!(stats.max_number(), 700);
        assert_eq!(stats.missing_below_max(), 698);
        assert_eq!(stats.duplicated_numbers(), 0);
    }
}
