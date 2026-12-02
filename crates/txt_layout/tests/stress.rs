use txt_core::pattern::SplitRules;
use txt_doc::doc::Doc;
use txt_layout::cache::{CacheKey, LayoutCache};
use txt_layout::fake::FakeMeasure;
use txt_layout::page::layout_chapter;

const PARAGRAPH: &str = "夜色压在屋脊上，风从瓦缝里挤进来，像有谁在低声数着日子。他把灯芯剪短了一截，光就矮下去，屋子里忽然多出许多影子来。\n\n";

/// 造一份"像真书"的合成文本：每章一个标题行 + 若干正文段落，总字节数接近 target_bytes。
fn synthetic(target_bytes: usize, chapters: usize) -> String {
    let mut text = String::with_capacity(target_bytes + 4096);
    let per_chapter = target_bytes / chapters.max(1);

    for chapter in 1..=chapters {
        text.push_str(&format!("第{chapter}章 夜行\n\n"));
        let mut written = 0;
        while written < per_chapter {
            text.push_str(PARAGRAPH);
            written += PARAGRAPH.len();
        }
    }

    text
}

fn chunk_end(total: usize, start: usize) -> usize {
    (start + 2000).min(total)
}

#[test]
fn two_megabyte_document_lays_out_end_to_end() {
    let text = synthetic(2 * 1024 * 1024, 50);
    let doc = Doc::new(&text, &SplitRules::default());

    assert!(doc.len() > 1000, "合成文档应当有上千个块");

    let mut measure = FakeMeasure::new(10.0, 20.0);
    let mut cache = LayoutCache::new(3);

    let mut total_lines = 0usize;
    let mut expected_line_start = 0u32;
    let mut start = 0usize;

    while start < doc.len() {
        let end = chunk_end(doc.len(), start);
        let key = CacheKey::new(start, start..end, 600.0, 800.0, 1);
        let layout = cache.layout(&doc, key, &mut measure);

        // 行区间必须首尾相接，且本章首行从首块起点开始
        let first_byte = doc.blocks()[start].start();
        assert_eq!(
            layout.lines.first().unwrap().range.start,
            first_byte,
            "本章首行必须从首块起点开始"
        );
        assert_eq!(
            layout.lines.first().unwrap().range.start,
            expected_line_start
        );

        for pair in layout.lines.windows(2) {
            assert_eq!(pair[0].range.end, pair[1].range.start, "行区间必须首尾相接");
        }

        expected_line_start = layout.lines.last().unwrap().range.end;
        total_lines += layout.lines.len();

        // 页结构：非空、行不丢、top 递增、每页至少一行
        assert!(!layout.pages.is_empty(), "非空章必须至少一页");
        let mut previous_top = f32::NEG_INFINITY;
        for page in &layout.pages {
            assert!(page.top > previous_top, "页 top 必须递增");
            previous_top = page.top;
            assert!(!page.lines.is_empty(), "页不能是空的");
            assert!(page.height > 0.0, "页高必须为正");
        }
        assert_eq!(
            layout.pages.first().unwrap().lines.start,
            0,
            "首页必须从第 0 行开始"
        );
        assert_eq!(
            layout.pages.last().unwrap().lines.end,
            layout.lines.len(),
            "末页必须收完全部行"
        );

        start = end;
    }

    assert_eq!(
        expected_line_start,
        text.len() as u32,
        "所有章的行区间必须拼成完整文本"
    );
    assert!(total_lines >= doc.len(), "每个块至少占一行");
}

#[test]
fn one_megabyte_single_line_does_not_blow_up() {
    let mut text = String::with_capacity(1024 * 1024 + 8);
    while text.len() < 1024 * 1024 {
        text.push('字');
    }

    let doc = Doc::new(&text, &SplitRules::default());
    assert_eq!(doc.len(), 1, "没有换行就是一块");

    let mut measure = FakeMeasure::new(10.0, 20.0);
    let layout = layout_chapter(&doc, 0..1, &mut measure, 600.0, 800.0);

    assert!(!layout.pages.is_empty());
    for page in &layout.pages {
        assert!(!page.lines.is_empty(), "超高单行也不能产生空页");
    }
    assert_eq!(
        layout.lines.first().unwrap().range.start,
        0,
        "首行从 0 开始"
    );
    assert_eq!(
        layout.lines.last().unwrap().range.end,
        text.len() as u32,
        "末行收到文本末尾"
    );
}

#[test]
fn linear_forward_reading_layouts_each_chapter_once() {
    let text = synthetic(512 * 1024, 40);
    let doc = Doc::new(&text, &SplitRules::default());

    let mut measure = FakeMeasure::new(10.0, 20.0);
    let mut cache = LayoutCache::new(3);

    let mut start = 0usize;
    let mut chapters = 0usize;
    while start < doc.len() {
        let end = chunk_end(doc.len(), start);
        cache.layout(
            &doc,
            CacheKey::new(start, start..end, 600.0, 800.0, 1),
            &mut measure,
        );
        chapters += 1;
        start = end;
    }

    assert!(chapters > 3, "块数应当超过缓存容量");
    assert_eq!(cache.len(), 3, "缓存不得超出容量");
}

#[test]
#[ignore = "20 MB 级别，手动跑：cargo test --release -- --ignored --nocapture"]
fn twenty_megabyte_document() {
    let text = synthetic(20 * 1024 * 1024, 500);
    let build_start = std::time::Instant::now();
    let doc = Doc::new(&text, &SplitRules::default());
    let build_ms = build_start.elapsed().as_secs_f64() * 1000.0;

    let mut measure = FakeMeasure::new(10.0, 20.0);
    let mut cache = LayoutCache::new(3);

    let layout_start = std::time::Instant::now();
    let mut start = 0usize;
    let mut pages = 0usize;
    while start < doc.len() {
        let end = chunk_end(doc.len(), start);
        let layout = cache.layout(
            &doc,
            CacheKey::new(start, start..end, 600.0, 800.0, 1),
            &mut measure,
        );
        pages += layout.pages.len();
        start = end;
    }
    let layout_ms = layout_start.elapsed().as_secs_f64() * 1000.0;

    eprintln!(
        "字节 {} / 块 {} / 构建 {:.1} ms / 假度量全量分页 {:.1} ms / 页 {}",
        text.len(),
        doc.len(),
        build_ms,
        layout_ms,
        pages
    );

    assert!(doc.len() > 200_000, "20 MB 应当有二十万级块");
    assert!(pages > 5_000, "页数应当数千");
}
