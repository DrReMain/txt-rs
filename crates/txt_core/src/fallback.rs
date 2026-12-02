use crate::model::{BookMeta, ChapterMeta};

/// 一行都算不上标题时，按这个字节量左右切块
pub const DEFAULT_CHUNK_BYTES: usize = 4096;

/// 平均章长的下限。低于它的切分结果被判为"不合理"
pub const DEFAULT_MIN_AVG_BYTES: usize = 200;

/// 全书没有任何标题时的兜底：按字节量等长切成若干"部分"。
///
/// 切点优先落在空行（段落之间），其次换行，再次句末标点，最后才硬切。
/// 硬切也保证落在 UTF-8 字符边界上，不会切出半个汉字。
pub fn split_by_size(text: &str, chunk_bytes: usize) -> BookMeta {
    debug_assert!(text.len() <= u32::MAX as usize);
    debug_assert!(chunk_bytes >= 64);

    let source_bytes = text.len() as u32;
    let mut chapters: Vec<ChapterMeta> = Vec::new();
    let mut start = 0usize;

    while start < text.len() {
        let cut = find_cut(text, start, chunk_bytes);
        let title = format!("第{}部分", chapters.len() + 1);

        chapters.push(ChapterMeta::new(
            start as u32,
            (cut - start) as u32,
            title.as_str(),
        ));

        start = cut;
    }

    BookMeta {
        source_bytes,
        chapters,
    }
}

/// 切分结果是否可信：平均章长不能小到"这不是章节"的程度。
///
/// 用乘法而不是除法比较，避免 `source_bytes / chapters.len()` 在 len 为 0 时除零，
/// 也避免整数除法把 0.9 舍成 0。
pub fn looks_reasonable(
    chapters: &[ChapterMeta],
    source_bytes: u32,
    min_average_bytes: usize,
) -> bool {
    if chapters.is_empty() {
        return source_bytes == 0;
    }
    (chapters.len() as u64) * (min_average_bytes as u64) <= source_bytes as u64
}

/// 在 `start + chunk_bytes` 附近找一个合适的切点，返回切点字节偏移。
fn find_cut(text: &str, start: usize, chunk_bytes: usize) -> usize {
    let mut hard_end = (start + chunk_bytes).min(text.len());
    if hard_end >= text.len() {
        return text.len();
    }

    while hard_end > start && !text.is_char_boundary(hard_end) {
        hard_end -= 1;
    }

    let mut floor = start + chunk_bytes / 2;
    while floor < hard_end && !text.is_char_boundary(floor) {
        floor += 1;
    }

    let window = &text[floor..hard_end];

    if let Some(at) = window.rfind("\n\n") {
        return floor + at + 2;
    }

    if let Some(at) = window.rfind('\n') {
        return floor + at + 1;
    }

    for (offset, ch) in window.char_indices().rev() {
        if matches!(ch, '。' | '！' | '？' | '…') {
            return floor + offset + ch.len_utf8();
        }
    }

    let mut cut = hard_end;
    while cut > start && !text.is_char_boundary(cut) {
        cut -= 1;
    }

    cut.max(start + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_at_paragraph_boundary() {
        let body = "正文正文。\n\n".repeat(600);
        let book = split_by_size(&body, 4096);
        let first = &book.chapters[0];

        let slice = &body[first.range().start as usize..first.range().end as usize];
        assert!(slice.ends_with("\n\n"));
        assert!(book.validate().is_ok());
    }

    #[test]
    fn cuts_inside_one_huge_line_at_char_boundary() {
        let body = "汉".repeat(3000);
        let book = split_by_size(&body, 1024);

        assert_eq!(book.chapters.len(), 9);

        for chapter in &book.chapters {
            assert!(body.is_char_boundary(chapter.start as usize));
            assert!(body.is_char_boundary(chapter.end() as usize));
            assert!(chapter.len > 0);
        }

        assert!(book.validate().is_ok());
    }

    #[test]
    fn empty_text_has_no_chapters() {
        let book = split_by_size("", 4096);

        assert!(book.chapters.is_empty());
        assert!(book.validate().is_ok());
    }

    #[test]
    fn short_text_is_one_chapter() {
        let book = split_by_size("短文。", 4096);

        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].title.as_ref(), "第1部分");
        assert_eq!(book.chapters[0].len as usize, "短文。".len());
    }

    #[test]
    fn reasonableness_is_about_average_length() {
        let chapters = vec![
            ChapterMeta::new(0, 100, "a"),
            ChapterMeta::new(100, 100, "b"),
        ];

        assert!(looks_reasonable(&chapters, 200, 100));
        assert!(!looks_reasonable(&chapters, 200, 101));
        assert!(looks_reasonable(&[], 0, 100));
        assert!(!looks_reasonable(&[], 10, 100));
    }
}
