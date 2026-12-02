use txt_core::pattern::SplitRules;
use txt_core::split::split;

/// 一个极小的伪随机数发生器（LCG），只为让用例可复现，不引入任何依赖。
///
/// 参数取自 Knuth 的 MMIX 常数，使用 `wrapping_mul` 保证溢出按 u64 回绕。
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed)
    }

    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }

    fn below(&mut self, bound: u32) -> u32 {
        self.next_u32() % bound
    }

    fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
        let index = self.below(items.len() as u32) as usize;
        items[index]
    }
}

/// 用随机的标题形态 + 随机正文 + 随机行尾拼一本"书"。
fn build_book(rng: &mut Rng) -> String {
    const UNITS: &[&str] = &["章", "节", "回", "卷", "篇"];
    const SEPARATORS: &[&str] = &["", " ", "\t", "：", "： ", "  "];
    const BODIES: &[&str] = &[
        "正文第一段，写得有点长。\n",
        "\n",
        "这一行故意写得很长很长，长到超过六十个字符的阈值，这样它就不应该被当成标题，只应该被当成正文：一二三四五六七八九十。\n",
        "「引号开头的对白。」\n",
    ];

    let ending = rng.pick(&["\n", "\r\n", "\r"]);
    let mut text = String::new();
    let chapter_count = 1 + rng.below(6);

    if rng.below(4) == 0 {
        text.push_str("版权声明：本书仅供学习使用。");
        text.push_str(ending);
        text.push_str(ending);
    }

    for _ in 0..chapter_count {
        let number = match rng.below(3) {
            0 => format!("{}", 1 + rng.below(300)),
            1 => "１２".to_string(),
            _ => "一百零二".to_string(),
        };

        text.push('第');
        if rng.below(3) == 0 {
            text.push(' ');
        }
        text.push_str(&number);
        text.push_str(rng.pick(UNITS));
        text.push_str(rng.pick(SEPARATORS));

        if rng.below(4) != 0 {
            text.push_str(rng.pick(&["开端", "转折", "收束", "尾声", "第一节", "第249章"]));
        }

        text.push_str(ending);

        let body_lines = 1 + rng.below(4);
        for _ in 0..body_lines {
            text.push_str(rng.pick(BODIES));
        }
    }

    text
}

#[test]
fn random_books_keep_the_invariants() {
    let mut most_chapters = 0;

    for seed in 1..=400u64 {
        let mut rng = Rng::new(seed);
        let text = build_book(&mut rng);

        let book = split(&text, &SplitRules::default());
        let again = split(&text, &SplitRules::default());

        assert_eq!(book, again, "seed {seed} 两次切分应一致：{text:?}");
        assert_eq!(book.source_bytes as usize, text.len(), "seed {seed} 字节数");
        assert!(
            book.validate().is_ok(),
            "seed {seed} 元数据自相矛盾：{text:?}"
        );
        assert!(
            !book.chapters.is_empty(),
            "seed {seed} 非空文本不该切出零章"
        );
        most_chapters = most_chapters.max(book.chapters.len());

        let mut rebuilt = String::new();
        for chapter in &book.chapters {
            assert!(!chapter.title.is_empty(), "seed {seed} 标题为空");
            assert!(
                !chapter.title.ends_with(':') && !chapter.title.ends_with('：'),
                "seed {seed} 标题残留悬空冒号：{}",
                chapter.title
            );
            rebuilt.push_str(&text[chapter.range().start as usize..chapter.range().end as usize]);
        }
        assert_eq!(rebuilt, text, "seed {seed} 章节拼接应还原原文");
    }

    assert!(
        most_chapters > 1,
        "随机样本没有产生任何多章书，用例已经退化"
    );
}
