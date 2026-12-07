use core::ops::Range;

// 分章结果：标题（已剥离）+ 正文段。章号不在这里编，由 `Book` 按顺序给
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitChapter {
    pub title: Option<String>,
    pub body: Range<u32>,
}

// 逐行扫描，行首命中"第 + 数字 + 章/回/节/卷"就把整行当标题。
//
// 规则刻意做小：不识别目录页、不去重、不处理卷中卷。这些等真数据暴露了再说，
// 提前猜只会写出一堆没人能验证的分支。
pub fn split(text: &str) -> Vec<SplitChapter> {
    // (行首字节, 正文起点, 标题)
    let mut marks: Vec<(usize, usize, String)> = Vec::new();
    let mut line_start = 0usize;

    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        if let Some(heading) = heading_of(content) {
            marks.push((line_start, line_start + line.len(), heading.to_owned()));
        }
        line_start += line.len();
    }

    let mut chapters = Vec::new();

    // 第一个标题之前还有内容：单独作为一章，且没有标题
    let first_start = marks.first().map_or(text.len(), |(start, _, _)| *start);
    if !text[..first_start].trim().is_empty() {
        chapters.push(SplitChapter {
            title: None,
            body: 0..first_start as u32,
        });
    }

    for (index, (_, body_start, title)) in marks.iter().enumerate() {
        let end = marks
            .get(index + 1)
            .map_or(text.len(), |(start, _, _)| *start);
        chapters.push(SplitChapter {
            title: Some(title.clone()),
            body: *body_start as u32..end as u32,
        });
    }

    chapters
}

// 行首是不是标题。返回整行（已 trim 两端空白）作为标题文本
//
// 汉字数字的码位不连续（"一" U+4E00、"二" U+4E8C、"九" U+4E5D），
// 不能写成 '一'..='九' 的范围，否则只认得一、三、七、九
fn heading_of(line: &str) -> Option<&str> {
    let line = line.trim();
    let rest = line.strip_prefix('第')?;

    let mut digits = 0usize;
    let mut end = 0usize;
    for (index, ch) in rest.char_indices() {
        let is_digit = ch.is_ascii_digit()
            || matches!(
                ch,
                '一' | '二'
                    | '三'
                    | '四'
                    | '五'
                    | '六'
                    | '七'
                    | '八'
                    | '九'
                    | '十'
                    | '百'
                    | '千'
                    | '零'
                    | '〇'
                    | '两'
            );
        if !is_digit {
            break;
        }
        digits += 1;
        end = index + ch.len_utf8();
    }
    if digits == 0 {
        return None;
    }

    // "第一回合"这种不是标题：单位字后面必须什么都没有，或者是空白/标点
    let mut after = rest[end..].chars();
    let unit = after.next()?;
    if !matches!(unit, '章' | '回' | '节' | '卷') {
        return None;
    }
    match after.next() {
        None => Some(line),
        Some(next)
            if next.is_whitespace() || matches!(next, '、' | '，' | '。' | '：' | ':' | '·') =>
        {
            Some(line)
        }
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bodies(text: &str) -> Vec<(Option<String>, &str)> {
        split(text)
            .into_iter()
            .map(|part| {
                let body = &text[part.body.start as usize..part.body.end as usize];
                (part.title, body)
            })
            .collect()
    }

    #[test]
    fn splits_into_chapters_without_heading_in_body() {
        let text = "第一回 甲\n正文一\n正文二\n第二回 乙\n正文三\n";
        let parts = bodies(text);

        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0.as_deref(), Some("第一回 甲"));
        assert_eq!(parts[0].1, "正文一\n正文二\n");
        assert_eq!(parts[1].1, "正文三\n");
    }

    #[test]
    fn preamble_becomes_an_untitled_chapter() {
        let text = "楔子一段。\n第一回 甲\n正文。\n";
        let parts = bodies(text);

        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0, None);
        assert_eq!(parts[0].1, "楔子一段。\n");
        assert_eq!(parts[1].0.as_deref(), Some("第一回 甲"));
    }

    #[test]
    fn arabic_numbers_are_accepted() {
        let text = "第12章 甲\n正文。\n";
        let parts = bodies(text);

        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].0.as_deref(), Some("第12章 甲"));
    }

    #[test]
    fn numbers_keep_the_order_they_appear_in() {
        // 原文数字乱序也照出现顺序切，编号是 Book 的事
        let text = "第700章 甲\n正文一\n第3章 乙\n正文二\n";
        let parts = bodies(text);

        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0.as_deref(), Some("第700章 甲"));
        assert_eq!(parts[1].0.as_deref(), Some("第3章 乙"));
    }

    #[test]
    fn crlf_headings_are_trimmed() {
        let text = "第一回 甲\r\n正文一\r\n第二回 乙\r\n正文二\r\n";
        let parts = bodies(text);

        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0.as_deref(), Some("第一回 甲"));
        assert!(!parts[1].0.as_deref().unwrap().contains('\r'));
    }

    #[test]
    fn empty_or_blank_text_has_no_chapters() {
        assert!(split("").is_empty());
        assert!(split("   \n\n  \n").is_empty());
    }

    #[test]
    fn a_book_of_only_headings_still_splits() {
        let chapters = split("第一章\n第二章\n");

        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].body.start, chapters[0].body.end);
    }

    #[test]
    fn plain_paragraphs_are_not_headings() {
        assert!(heading_of("第三天他就走了").is_none());
        assert!(heading_of("第一回合").is_none());
        assert!(heading_of("第甲章").is_none());
        assert!(heading_of("第一回 甲").is_some());
    }

    #[test]
    fn every_body_stays_inside_the_text() {
        let text = "序\n第一回 甲\n正文一\n第二回 乙\n正文二";
        for part in split(text) {
            assert!(part.body.start <= part.body.end);
            assert!(part.body.end as usize <= text.len());
        }
    }
}
