use crate::fallback::split_by_size;
use crate::hygiene::dedupe_neighbor_candidates;
use crate::model::{BookMeta, ChapterMeta};
use crate::pattern::SplitRules;
use crate::stats::scan;

const PREFACE_TITLE: &str = "前言";

/// 把全文按标题切成章节。
///
/// 不变量：章节首尾相接、覆盖全文，且每章长度大于 0（`BookMeta::validate` 会再核一遍）。
/// 这些不变量正是"客户端能按 `start/len` 直接切片渲染"的前提。
///
/// 调用方保证 `text.len() <= u32::MAX`（导入层已按 1 亿字节硬拒）。
pub fn split(text: &str, rules: &SplitRules) -> BookMeta {
    debug_assert!(text.len() <= u32::MAX as usize);

    let (mut headings, _) = scan(text, rules);
    dedupe_neighbor_candidates(&mut headings);

    let source_bytes = text.len() as u32;

    if headings.is_empty() {
        return split_by_size(text, rules.fallback_chunk_bytes);
    }

    let mut chapters: Vec<ChapterMeta> = Vec::with_capacity(headings.len() + 1);

    let first_start = headings[0].start as u32;
    let has_preface = !text[..first_start as usize].trim().is_empty();

    if has_preface {
        chapters.push(ChapterMeta::new(0, first_start, PREFACE_TITLE));
    }

    for (index, heading) in headings.iter().enumerate() {
        let start = if index == 0 && !has_preface {
            0
        } else {
            heading.start as u32
        };

        let end = match headings.get(index + 1) {
            Some(next) => next.start as u32,
            None => source_bytes,
        };

        let title = if heading.title.is_empty() {
            text[heading.start..heading.end]
                .trim()
                .trim_end_matches([' ', '\t', '\u{3000}', ':', '：'])
        } else {
            heading.title
        };

        chapters.push(ChapterMeta::new(start, end - start, title));
    }

    BookMeta {
        source_bytes,
        chapters,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(book: &BookMeta) -> Vec<String> {
        book.chapters.iter().map(|c| c.title.to_string()).collect()
    }

    #[test]
    fn splits_contiguous_chapters_and_covers_whole_text() {
        let rules = SplitRules::default();
        let body = "第1章 甲\n正文一。\n第2章 乙\n正文二。";
        let book = split(body, &rules);

        assert_eq!(book.source_bytes as usize, body.len());
        assert_eq!(book.chapters.len(), 2);
        assert_eq!(titles(&book), vec!["甲", "乙"]);
        assert_eq!(book.chapters[0].start, 0);
        assert_eq!(book.chapters[0].len as usize, "第1章 甲\n正文一。\n".len());
        assert!(book.validate().is_ok());

        let second = &book.chapters[1];
        let slice = &body[second.range().start as usize..second.range().end as usize];
        assert!(slice.starts_with("第2章 乙"));
        assert!(slice.ends_with("正文二。"));
    }

    #[test]
    fn keeps_preface_before_first_heading() {
        let rules = SplitRules::default();
        let body = "作者的话：随便写写。\n\n第1章 甲\n正文。";
        let book = split(body, &rules);

        assert_eq!(titles(&book), vec!["前言", "甲"]);
        assert_eq!(
            book.chapters[0].len as usize,
            "作者的话：随便写写。\n\n".len()
        );
        assert!(book.validate().is_ok());
    }

    #[test]
    fn empty_title_falls_back_to_the_heading_line_itself() {
        let rules = SplitRules::default();
        let book = split("第一章\n\n正文。\n第二章\n\n正文。\n", &rules);

        assert_eq!(titles(&book), vec!["第一章", "第二章"]);
        assert!(book.validate().is_ok());
    }

    #[test]
    fn book_without_headings_becomes_one_chapter() {
        let rules = SplitRules::default();
        let book = split("没有任何章节标题的文字。\n第二行。\n", &rules);

        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].len as usize, book.source_bytes as usize);
        assert!(book.validate().is_ok());

        let empty = split("", &rules);
        assert!(empty.chapters.is_empty());
        assert!(empty.validate().is_ok());
    }

    #[test]
    fn whitespace_before_first_heading_is_folded_into_it() {
        let rules = SplitRules::default();
        let body = "\n\n第1章 甲\n正文。\n";
        let book = split(body, &rules);

        assert_eq!(titles(&book), vec!["甲"]);
        assert_eq!(book.chapters[0].start, 0);
        assert_eq!(book.chapters[0].len as usize, body.len());
        assert!(book.validate().is_ok());
    }

    #[test]
    fn empty_title_drops_dangling_separator() {
        let rules = SplitRules::default();
        let book = split("第249章：\n正文。\n", &rules);

        assert_eq!(titles(&book), vec!["第249章"]);
    }

    #[test]
    fn trailing_blank_lines_belong_to_the_last_chapter() {
        let rules = SplitRules::default();
        let body = "第1章 甲\n正文。\n\n\n";
        let book = split(body, &rules);

        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].len as usize, body.len());
        assert!(book.validate().is_ok());
    }
}
