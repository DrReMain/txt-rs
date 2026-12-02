use crate::stats::Heading;

/// 去掉"同一章被粘了两遍"的重复。
///
/// 判据是"**相邻候选** + 章号相同 + 标题相同"——两个候选之间没有别的候选，
/// 不管中间隔了多少行正文。实测样本里这种重复的间隔是 0、17、20、31 行，
/// 所以不能要求行号紧挨着。
///
/// 反面例子（样本里真实存在、必须**不**去重）：
/// - 同一章号、不同标题（作者标错号，如"第175章 秘书的工作"后又出现"第175章 锯齿火麻"）；
/// - 相距几百行的同号不同标题（合集 / 断更后续写）。
pub fn dedupe_neighbor_candidates(headings: &mut Vec<Heading<'_>>) -> usize {
    let mut kept: Vec<Heading<'_>> = Vec::with_capacity(headings.len());

    for heading in headings.iter().copied() {
        let is_dup = kept
            .last()
            .is_some_and(|prev| prev.number == heading.number && prev.title == heading.title);

        if !is_dup {
            kept.push(heading);
        }
    }

    let dropped = headings.len() - kept.len();
    *headings = kept;
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::SplitRules;
    use crate::stats::scan;

    #[test]
    fn drops_repeat_separated_by_body_text() {
        let rules = SplitRules::default();
        let body = "第1章 甲\n正文一。\n正文二。\n\n第1章 甲\n第2章 乙\n";
        let (mut list, _) = scan(body, &rules);

        assert_eq!(dedupe_neighbor_candidates(&mut list), 1);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].number, 2);
    }

    #[test]
    fn keeps_same_number_with_different_title() {
        let rules = SplitRules::default();
        let (mut list, _) = scan("第175章 秘书的工作\n正文\n第175章 锯齿火麻\n", &rules);

        assert_eq!(dedupe_neighbor_candidates(&mut list), 0);
    }

    #[test]
    fn keeps_same_title_far_apart_with_other_chapters_between() {
        let rules = SplitRules::default();
        let (mut list, _) = scan("第1章 甲\n第2章 乙\n第3章 丙\n第1章 甲\n", &rules);

        assert_eq!(dedupe_neighbor_candidates(&mut list), 0);
        assert_eq!(list.len(), 4);
    }
}
