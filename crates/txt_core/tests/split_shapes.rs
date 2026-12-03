use txt_core::pattern::SplitRules;
use txt_core::split::split;

/// 一组手工构造的"真实世界标题形态"，每条形如 (说明, 原文, 期望的各章标题)。
///
/// 这里刻意不复刻任何真实作品：`sample/` 不进 git，也就不能成为项目依赖。
///
/// 更硬的一条：**任何进入 git 的文件都不得含有 `sample/` 下真实作品的标题、章节名或正文片段**。
/// 那些作品有版权，本地阅读没问题，但一旦推送到远端就是风险。
/// 测试需要的文字一律用公版名著（三国、红楼、西游等）或纯合成文本。
/// 表中每一条都对应现实样本里出现过的**形态**，但不摘录其**内容**。
const SHAPES: &[(&str, &str, &[&str])] = &[
    (
        "紧贴式：单位字后没有分隔符直接接标题",
        "第一章开始\n正文一。\n第二章结束\n正文二。\n",
        &["开始", "结束"],
    ),
    (
        "全角冒号分隔",
        "第一章：起点\n正文一。\n第二章：终点\n正文二。\n",
        &["起点", "终点"],
    ),
    (
        "半角空格分隔，第与数字之间也有空格",
        "第 12 章 转折\n正文一。\n第 13 章 收束\n正文二。\n",
        &["转折", "收束"],
    ),
    (
        "制表符分隔",
        "第12章\t黄昏\n正文一。\n第13章\t黎明\n正文二。\n",
        &["黄昏", "黎明"],
    ),
    (
        "空标题带悬空冒号，回填标题行原文并去掉冒号",
        "第249章：\n正文一。\n第250章 结局\n正文二。\n",
        &["第249章", "结局"],
    ),
    (
        "中文数字与阿拉伯数字并存",
        "第一百零二章 云起\n正文一。\n第103章 风落\n正文二。\n",
        &["云起", "风落"],
    ),
    (
        "四种单位字混用",
        "第一篇 起\n正文。\n第一卷 承\n正文。\n第一回 转\n正文。\n第一节 合\n正文。\n",
        &["起", "承", "转", "合"],
    ),
    (
        "章号不连续，缺口合法",
        "第一章 甲\n正文一。\n第三章 丙\n正文二。\n第五章 戊\n正文三。\n",
        &["甲", "丙", "戊"],
    ),
    (
        "相邻候选重复且同号同题，只留一条",
        "第一章 甲\n正文一。\n第一章 甲\n正文一。\n第二章 乙\n正文二。\n",
        &["甲", "乙"],
    ),
    (
        "同号不同题不算重复",
        "第12章 归途\n正文一。\n第12章 灯下\n正文二。\n",
        &["归途", "灯下"],
    ),
    (
        "首章之前有正文，单列前言并仍从 0 开始",
        "版权声明：本书仅供学习。\n\n第一章 开端\n正文一。\n",
        &["前言", "开端"],
    ),
    (
        "首章之前只有空白，并入第一章",
        "\n\n   \n第一章 开端\n正文一。\n",
        &["开端"],
    ),
];

#[test]
fn heading_shapes_split_as_expected() {
    for &(label, text, expected_titles) in SHAPES {
        let book = split(text, &SplitRules::default());
        let titles: Vec<&str> = book.chapters.iter().map(|c| c.title.as_ref()).collect();

        assert_eq!(titles, expected_titles, "{label}");
        assert!(book.validate().is_ok(), "{label} 元数据自相矛盾");
    }
}

#[test]
fn line_endings_do_not_change_the_result() {
    let lf = "第一章 甲\n正文一。\n第二章 乙\n正文二。\n";
    let crlf = "第一章 甲\r\n正文一。\r\n第二章 乙\r\n正文二。\r\n";
    let cr = "第一章 甲\r正文一。\r第二章 乙\r正文二。\r";

    let lf_book = split(lf, &SplitRules::default());
    let crlf_book = split(crlf, &SplitRules::default());
    let cr_book = split(cr, &SplitRules::default());

    assert_eq!(lf_book.chapters.len(), 2);
    assert_eq!(crlf_book.chapters.len(), 2);
    assert_eq!(cr_book.chapters.len(), 2);

    for (index, (left, right)) in lf_book
        .chapters
        .iter()
        .zip(crlf_book.chapters.iter())
        .enumerate()
    {
        assert_eq!(
            left.title, right.title,
            "第 {index} 章标题应不受行尾风格影响"
        );
    }

    for (index, (left, right)) in lf_book
        .chapters
        .iter()
        .zip(cr_book.chapters.iter())
        .enumerate()
    {
        assert_eq!(
            left.title, right.title,
            "第 {index} 章标题应不受行尾风格影响"
        );
    }

    assert!(cr_book.validate().is_ok());
}

#[test]
fn headingless_text_falls_back_to_size_chunks() {
    let body = "正文段落。\n\n".repeat(400);
    let book = split(&body, &SplitRules::default());

    assert!(book.chapters.len() >= 2, "无标题长文本必须被切成多块");
    assert!(book.validate().is_ok());

    for (index, chapter) in book.chapters.iter().enumerate() {
        assert_eq!(
            chapter.title.as_ref(),
            format!("第{}部分", index + 1).as_str()
        );
    }
}

#[test]
fn one_huge_line_is_cut_on_char_boundaries() {
    let body = "汉".repeat(9000);
    let book = split(&body, &SplitRules::default());

    assert!(book.chapters.len() >= 2);
    assert!(book.validate().is_ok());

    for chapter in &book.chapters {
        assert!(body.is_char_boundary(chapter.start as usize));
        assert!(body.is_char_boundary(chapter.end() as usize));
    }
}

#[test]
fn every_split_is_lossless() {
    let cases: &[&str] = &[
        "第一章 甲\n正文一。\n第二章 乙\n正文二。\n",
        "第 12 章 转折\n正文一。\n\n\n第 13 章 收束\n正文二。",
        "第一章：\n正文一。\n",
        "",
        "第一章\n",
        "正文段落。\n\n",
    ];

    for text in cases {
        let book = split(text, &SplitRules::default());

        assert_eq!(book.source_bytes as usize, text.len());
        assert!(book.validate().is_ok(), "{text:?} 元数据自相矛盾");

        let mut rebuilt = String::new();
        for chapter in &book.chapters {
            rebuilt.push_str(&text[chapter.range().start as usize..chapter.range().end as usize]);
        }
        assert_eq!(rebuilt, *text, "{text:?} 章节拼接应还原原文");
    }
}
