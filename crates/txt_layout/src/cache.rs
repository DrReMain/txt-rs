use core::ops::Range;

use txt_doc::doc::Doc;

use crate::measure::Measure;
use crate::page::{ChapterLayout, layout_chapter};

/// 缓存键：一章的版式只由"块范围 + 宽高 + 样式"决定。
///
/// 浮点宽高先量化成整数像素，否则 600.0 与 600.0001 会被当成两次排版。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheKey {
    pub chapter: usize,
    pub blocks: Range<usize>,
    pub width_px: u32,
    pub height_px: u32,
    pub style: u64,
}

impl CacheKey {
    pub fn new(chapter: usize, blocks: Range<usize>, width: f32, height: f32, style: u64) -> Self {
        Self {
            chapter,
            blocks,
            width_px: quantize(width),
            height_px: quantize(height),
            style,
        }
    }
}

fn quantize(value: f32) -> u32 {
    if value.is_finite() && value > 0.0 {
        value.round().min(u32::MAX as f32) as u32
    } else {
        0
    }
}

/// 章级排版缓存，按"最近最少使用"淘汰。
///
/// 一次只留几章（建议 3：上一章 / 当前章 / 下一章），因为整本排不动。
pub struct LayoutCache {
    capacity: usize,
    entries: Vec<Entry>,
    tick: u64,
}

struct Entry {
    key: CacheKey,
    layout: ChapterLayout,
    last_used: u64,
}

impl LayoutCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: Vec::new(),
            tick: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.tick = 0;
    }

    /// 取一章的排版，命中就不重排。
    pub fn layout(
        &mut self,
        doc: &Doc<'_>,
        key: CacheKey,
        measure: &mut dyn Measure,
    ) -> &ChapterLayout {
        self.tick += 1;

        if let Some(position) = self.entries.iter().position(|entry| entry.key == key) {
            self.entries[position].last_used = self.tick;
            return &self.entries[position].layout;
        }

        let layout = layout_chapter(
            doc,
            key.blocks.clone(),
            measure,
            key.width_px as f32,
            key.height_px as f32,
        );

        if self.entries.len() >= self.capacity {
            let victim = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(index, _)| index)
                .expect("capacity 至少为 1，entries 不会为空");
            self.entries.remove(victim);
        }

        self.entries.push(Entry {
            key,
            layout,
            last_used: self.tick,
        });

        &self.entries.last().expect("刚推入，必然存在").layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::fake::FakeMeasure;
    use crate::line::LineBox;
    use txt_core::pattern::SplitRules;

    /// 记录 wrap 被调用几次，用来判断"命中缓存后是否真的没重排"。
    struct Counting {
        inner: FakeMeasure,
        calls: usize,
    }

    impl Counting {
        fn new() -> Self {
            Self {
                inner: FakeMeasure::new(10.0, 20.0),
                calls: 0,
            }
        }
    }

    impl Measure for Counting {
        fn wrap(&mut self, text: &str, width: f32) -> Vec<LineBox> {
            self.calls += 1;
            self.inner.wrap(text, width)
        }

        fn line_height(&self) -> f32 {
            self.inner.line_height()
        }
    }

    fn make_doc() -> Doc<'static> {
        Doc::new("一\n二\n三\n四\n五", &SplitRules::default())
    }

    fn key(chapter: usize, width: f32, height: f32) -> CacheKey {
        CacheKey::new(chapter, 0..5, width, height, 7)
    }

    #[test]
    fn second_call_is_a_hit_and_does_not_reshape() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(3);
        let mut measure = Counting::new();

        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        let after_first = measure.calls;
        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);

        assert_eq!(measure.calls, after_first, "命中缓存不应再折行");
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn different_chapter_misses() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(3);
        let mut measure = Counting::new();

        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        let after_first = measure.calls;
        cache.layout(&doc, key(1, 600.0, 800.0), &mut measure);

        assert!(measure.calls > after_first);
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn different_width_misses() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(3);
        let mut measure = Counting::new();

        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        let after_first = measure.calls;
        cache.layout(&doc, key(0, 601.0, 800.0), &mut measure);

        assert!(measure.calls > after_first, "宽度变了必须重排");
    }

    #[test]
    fn different_height_misses() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(3);
        let mut measure = Counting::new();

        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        let after_first = measure.calls;
        cache.layout(&doc, key(0, 600.0, 801.0), &mut measure);

        assert!(measure.calls > after_first, "高度变了必须重排");
    }

    #[test]
    fn different_style_misses() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(3);
        let mut measure = Counting::new();

        cache.layout(&doc, CacheKey::new(0, 0..5, 600.0, 800.0, 7), &mut measure);
        let after_first = measure.calls;
        cache.layout(&doc, CacheKey::new(0, 0..5, 600.0, 800.0, 8), &mut measure);

        assert!(measure.calls > after_first, "样式变了必须重排");
    }

    #[test]
    fn sub_pixel_difference_quantizes_to_the_same_key() {
        let a = CacheKey::new(0, 0..5, 600.2, 800.4, 7);
        let b = CacheKey::new(0, 0..5, 600.0, 800.0, 7);

        assert_eq!(a, b, "亚像素差异不该触发重排");
    }

    #[test]
    fn over_capacity_evicts_the_least_recently_used() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(2);
        let mut measure = Counting::new();

        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        cache.layout(&doc, key(1, 600.0, 800.0), &mut measure);
        cache.layout(&doc, key(2, 600.0, 800.0), &mut measure);

        assert_eq!(cache.len(), 2, "容量上限必须守住");

        let after = measure.calls;
        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        assert!(measure.calls > after, "第 0 章已被淘汰，必须重排");
    }

    #[test]
    fn touched_entry_survives_eviction() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(2);
        let mut measure = Counting::new();

        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        cache.layout(&doc, key(1, 600.0, 800.0), &mut measure);
        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        cache.layout(&doc, key(2, 600.0, 800.0), &mut measure);

        let after = measure.calls;
        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        assert_eq!(measure.calls, after, "刚访问过的第 0 章应还在");

        cache.layout(&doc, key(1, 600.0, 800.0), &mut measure);
        assert!(measure.calls > after, "第 1 章最久未用，应被淘汰");
    }

    #[test]
    fn clear_drops_everything() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(3);
        let mut measure = Counting::new();

        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        cache.clear();

        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);

        let after = measure.calls;
        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        assert!(measure.calls > after, "清空后必须重排");
    }

    #[test]
    fn zero_capacity_is_clamped_to_one() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(0);
        let mut measure = Counting::new();

        cache.layout(&doc, key(0, 600.0, 800.0), &mut measure);
        cache.layout(&doc, key(1, 600.0, 800.0), &mut measure);

        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn cached_layout_matches_a_direct_layout() {
        let doc = make_doc();
        let mut cache = LayoutCache::new(3);
        let mut cached_measure = Counting::new();
        let cached = cache
            .layout(&doc, key(0, 600.0, 800.0), &mut cached_measure)
            .clone();

        let mut direct_measure = FakeMeasure::new(10.0, 20.0);
        let direct = layout_chapter(&doc, 0..5, &mut direct_measure, 600.0, 800.0);

        assert_eq!(cached, direct, "缓存内容必须与直排结果一致");
    }
}
