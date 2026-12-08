use crate::book::Body;

// 分章结果：标题已剥离，`body` 只覆盖正文
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitChapter {
    pub title: Option<String>,
    pub body: Body,
}

// 章节字面：只认形状，不解析数值。
// "第一回"与"第 7 章"都算标题行，但 1、2、3 这样的顺序号由 book 层统一分配
const UNITS: [char; 5] = ['章', '回', '节', '節', '卷'];
const NUMERALS: [char; 14] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '零', '一', '二', '三',
];
// 数字后面可能跟着的中文数位：十、百、千、两、几
const SCALES: [char; 5] = ['十', '百', '千', '两', '几'];

fn is_numeral(c: char) -> bool {
    NUMERALS.contains(&c) || SCALES.contains(&c)
}

// 行首是不是章节标题：`第` + 一串数字 + `章|回|节|卷`
// 刻意做小：不做目录页识别、不做重复标题去重、不处理卷中卷——等真数据暴露了再说
fn is_heading(line: &str) -> bool {
    let mut chars = line.trim_start().chars();
    if chars.next() != Some('第') {
        return false;
    }

    let mut digits = 0;
    loop {
        match chars.next() {
            Some(c) if is_numeral(c) => digits += 1,
            Some(c) if UNITS.contains(&c) && digits > 0 => return true,
            _ => return false,
        }
    }
}

pub fn split(text: &str) -> Vec<SplitChapter> {
    let mut chapters: Vec<SplitChapter> = Vec::new();
    // 当前章还没遇到标题时，标题为 None，正文从第一个非空字节起
    let mut open: Option<(Option<String>, usize)> = None;
    let mut offset = 0usize;

    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);

        if is_heading(line) {
            if let Some((title, start)) = open.take() {
                chapters.push(SplitChapter {
                    title,
                    body: start as u32..offset as u32,
                });
            }
            open = Some((Some(line.trim().to_owned()), offset + raw.len()));
        } else if open.is_none() && !line.trim().is_empty() {
            // 首个标题之前就有内容：单独算第 1 章，标题缺省
            open = Some((None, offset));
        }

        offset += raw.len();
    }

    if let Some((title, start)) = open {
        chapters.push(SplitChapter {
            title,
            body: start as u32..text.len() as u32,
        });
    }

    chapters
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(chapters: &[SplitChapter]) -> Vec<Option<&str>> {
        chapters.iter().map(|c| c.title.as_deref()).collect()
    }

    #[test]
    fn headings_are_recognised_by_shape() {
        assert!(is_heading("第一回 甲"));
        assert!(is_heading("第12章"));
        assert!(is_heading("  第三節 乙"));
        assert!(is_heading("第两百卷"));

        assert!(!is_heading("第一场 雪"));
        assert!(!is_heading("第 一 回"), "数字与单位之间不许有空格");
        assert!(!is_heading("章回体小说"));
        assert!(!is_heading(""));
    }

    #[test]
    fn heading_lines_become_titles_and_leave_the_body() {
        let text = "第一回 甲\n正文一\n第二回 乙\n正文二\n";
        let chapters = split(text);

        assert_eq!(
            titles(&chapters),
            vec![Some("第一回 甲"), Some("第二回 乙")]
        );
        assert_eq!(
            &text[chapters[0].body.start as usize..chapters[0].body.end as usize],
            "正文一\n"
        );
        assert_eq!(
            &text[chapters[1].body.start as usize..chapters[1].body.end as usize],
            "正文二\n"
        );
    }

    #[test]
    fn content_before_the_first_heading_becomes_an_untitled_chapter() {
        let text = "序言一段\n\n第一回 甲\n正文\n";
        let chapters = split(text);

        assert_eq!(titles(&chapters), vec![None, Some("第一回 甲")]);
        assert!(
            text[chapters[0].body.start as usize..chapters[0].body.end as usize].contains("序言")
        );
    }

    #[test]
    fn a_book_without_headings_is_one_chapter() {
        let chapters = split("只有正文\n没有标题\n");

        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].title, None);
    }

    #[test]
    fn empty_text_has_no_chapters() {
        assert!(split("").is_empty());
        assert!(split("\n\n\n").is_empty());
    }

    #[test]
    fn windows_line_endings_are_not_part_of_the_title() {
        let chapters = split("第一回 甲\r\n正文\r\n");

        assert_eq!(titles(&chapters), vec![Some("第一回 甲")]);
    }
}
