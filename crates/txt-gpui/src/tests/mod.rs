use gpui::{
    Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, WindowHandle, px,
    size,
};

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use txt_core::{BookEntry, BookId, Chapter, LibraryStore, TocEntry};

use super::*;
use crate::feature::directory::DirectoryView;
use crate::feature::font_size_picker::FontSizePicker;
use crate::feature::reading::FONT_SIZE_DEFAULT;
use crate::theme::paper::PaperKind;
use crate::ui::overlay::OverlayView;
use feature::shelf::{ShelfBook, ShelfView};

// 取某个 selector 的中心点，没画出来就 panic 并报出是谁
fn center_of(cx: &mut VisualTestContext, id: &'static str) -> Point<Pixels> {
    cx.debug_bounds(id)
        .unwrap_or_else(|| panic!("{id} was not drawn"))
        .center()
}

// (路由, 阅读页拿到的书, 提交版本, 绘制版本)
fn snapshot(
    cx: &VisualTestContext,
    handle: WindowHandle<Root>,
) -> (Route, Option<BookId>, u64, u64) {
    cx.read(|app| {
        let root = handle.read(app).expect("root view is gone");
        (
            root.route().clone(),
            root.reading().read(app).book(),
            root.rev(),
            root.seen_rev(),
        )
    })
}

fn history_len(cx: &VisualTestContext, handle: WindowHandle<Root>) -> usize {
    cx.read(|app| handle.read(app).expect("root is gone").history_len())
}

fn paper_of(cx: &VisualTestContext, handle: WindowHandle<Root>) -> PaperKind {
    cx.read(|app| {
        handle
            .read(app)
            .expect("root is gone")
            .reading()
            .read(app)
            .paper()
    })
}

// 关掉动效再开窗：headless 里推不动动画帧，布局会停在起始位置，点不到目标
fn open_app(cx: &mut TestAppContext) -> (WindowHandle<Root>, VisualTestContext) {
    open_app_sized(cx, size(px(1280.), px(720.)))
}

// 需要多页的测试用矮窗口：假书一章就十几行，720 高刚好一页放得下
fn open_app_sized(
    cx: &mut TestAppContext,
    window_size: gpui::Size<Pixels>,
) -> (WindowHandle<Root>, VisualTestContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    // 分页要真量行数：没有字体的话 shape_text 只能退回"每段一行"
    cx.update(|cx| {
        cx.text_system()
            .add_fonts(crate::assets::fonts())
            .expect("failed to load bundled fonts");
    });
    let handle = cx.open_window(window_size, Root::new);
    let visual = VisualTestContext::from_window(handle.into(), cx);
    visual.run_until_parked();
    (handle, visual)
}

// 矮窗口里书库的卡片会被裁到看不见，点不到，只能直接走"点开一本书"那条路
fn open_first_book(
    cx: &mut TestAppContext,
    window_size: gpui::Size<Pixels>,
) -> (WindowHandle<Root>, VisualTestContext) {
    let (handle, mut cx) = open_app_sized(cx, window_size);
    handle
        .update(&mut cx.cx, |root, window, cx| {
            let book = root.library().entries()[0].id.clone();
            root.navigate(
                Route::Reading {
                    book: book.clone(),
                    chapter: 1,
                },
                cx,
            );
            window.focus(root.focus_handle(), cx);
        })
        .ok();
    cx.run_until_parked();
    (handle, cx)
}

// 进入阅读页并弹出胶囊，供下面几条测试复用
fn open_reading_and_bar(cx: &mut VisualTestContext) {
    let target = center_of(cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(cx, "zone-center");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
}

// 再点胶囊里的"目录"，进入抽屉
fn open_reading_and_directory(cx: &mut VisualTestContext) {
    open_reading_and_bar(cx);
    let target = center_of(cx, "reader-directory");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
}

// 默认只有正文：胶囊、抽屉、返回都不该露面
#[gpui::test]
fn reading_page_starts_without_any_chrome(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);

    let target = center_of(&mut cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert!(cx.debug_bounds("reading-page").is_some(), "没切到阅读页");
    assert!(cx.debug_bounds("zone-center").is_some(), "热区没铺上");
    assert!(cx.debug_bounds("reader-bar").is_none(), "胶囊不该默认出现");
    assert!(cx.debug_bounds("directory-scrim").is_none());

    let (route, book, rev, seen) = snapshot(&cx, handle);
    assert!(
        matches!(route, Route::Reading { chapter: 1, .. }),
        "点第一本书应进第 1 章，实际 {route:?}"
    );
    assert!(book.is_some(), "路由变了，但子 view 没拿到参数");
    assert_eq!((rev, seen), (1, 1), "状态变了，但这一版没被画出来");
}

// 点中间热区弹胶囊，胶囊里的返回直接回书库
#[gpui::test]
fn center_zone_opens_the_bar_and_back_returns_to_shelf(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);

    assert!(
        cx.debug_bounds("reader-bar").is_some(),
        "点中间热区没弹胶囊"
    );

    let target = center_of(&mut cx, "reader-back");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert!(cx.debug_bounds("shelf-page").is_some(), "返回没回书库");
    assert!(
        cx.debug_bounds("reader-bar").is_none(),
        "回书库后胶囊该没了"
    );
    assert_eq!(snapshot(&cx, handle).0, Route::Shelf);
    assert_eq!(history_len(&cx, handle), 1, "历史栈应该只剩书库");
}

// 再点一次中间热区应该收起胶囊（toggle）
#[gpui::test]
fn center_zone_toggles_the_bar(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);
    assert!(cx.debug_bounds("reader-bar").is_some());

    // 胶囊挡住了下半屏，点上方中间区域
    let target = cx
        .debug_bounds("zone-center")
        .expect("zone not drawn")
        .origin
        + gpui::point(px(400.), px(40.));
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("reader-bar").is_none(),
        "再点一次中间热区应收起胶囊"
    );
}

// 点胶囊的遮罩层也能收起
#[gpui::test]
fn clicking_outside_the_bar_dismisses_it(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);
    assert!(cx.debug_bounds("reader-bar").is_some());

    let clear = center_of(&mut cx, "reader-bar-clear");
    cx.simulate_click(clear, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("reader-bar").is_none(),
        "点空白处没收起胶囊"
    );
}

// 胶囊里的"目录"打开抽屉，并把胶囊让开
#[gpui::test]
fn bar_directory_opens_the_drawer(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_directory(&mut cx);

    assert!(
        cx.debug_bounds("directory-scrim").is_some(),
        "点目录没开抽屉"
    );
    assert!(
        cx.debug_bounds("reader-bar").is_none(),
        "开抽屉时胶囊该让位"
    );
    assert!(
        cx.debug_bounds("chapter-list").is_some(),
        "章节列表没画出来"
    );
}

// 跳章是"就地替换"当前页：历史长度不变，返回直接回书库
#[gpui::test]
fn jumping_a_chapter_replaces_the_current_entry(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    open_reading_and_directory(&mut cx);

    let target = center_of(&mut cx, "chapter-2");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("directory-scrim").is_none(),
        "选完章该关掉目录"
    );
    let (route, book, rev, seen) = snapshot(&cx, handle);
    assert!(
        matches!(route, Route::Reading { chapter: 2, .. }),
        "跳章后路由没变：{route:?}"
    );
    assert!(book.is_some(), "跳章后子 view 应拿到书");
    assert_eq!((rev, seen), (2, 2), "跳章这一版没被画出来");
    assert_eq!(history_len(&cx, handle), 2, "跳章不该往历史里压新的一项");

    // 返回得先把胶囊叫出来
    let target = center_of(&mut cx, "zone-center");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "reader-back");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert_eq!(snapshot(&cx, handle).0, Route::Shelf, "返回应直接回书库");
}

// 造一个只有书单、没有正文的 store：书库的滚动与空态只关心条目数量
struct ShelfStore {
    books: Vec<BookEntry>,
}

impl LibraryStore for ShelfStore {
    fn list(&self) -> Vec<BookEntry> {
        self.books.clone()
    }

    fn toc(&self, _book: &BookId) -> Vec<TocEntry> {
        Vec::new()
    }

    fn chapter(&self, _book: &BookId, _number: u32) -> Option<Chapter> {
        None
    }

    fn text(&self, _book: &BookId) -> Option<Arc<str>> {
        None
    }
}

// 只开一个书库视图的窗口，不经过 Root
fn open_shelf(
    cx: &mut TestAppContext,
    count: usize,
    window_size: gpui::Size<Pixels>,
) -> (WindowHandle<feature::shelf::ShelfView>, VisualTestContext) {
    let books = (0..count)
        .map(|index| BookEntry {
            id: BookId::derive(index as u64 + 1, 1024),
            title: format!("测试书 {}", index + 1),
            chapters: 12,
            bytes: 48 * 1024,
        })
        .collect::<Vec<_>>();
    open_shelf_with(cx, books, window_size)
}

fn open_shelf_with(
    cx: &mut TestAppContext,
    books: Vec<BookEntry>,
    window_size: gpui::Size<Pixels>,
) -> (WindowHandle<feature::shelf::ShelfView>, VisualTestContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(|cx| {
        cx.text_system()
            .add_fonts(crate::assets::fonts())
            .expect("failed to load bundled fonts");
    });

    let store = Arc::new(ShelfStore { books });

    let handle = cx.open_window(window_size, move |_window, cx| {
        let books = store
            .books
            .iter()
            .cloned()
            .map(|entry| ShelfBook::new(entry, None))
            .collect::<Vec<_>>();
        ShelfView::new(books, cx)
    });
    let visual = VisualTestContext::from_window(handle.into(), cx);
    visual.run_until_parked();
    (handle, visual)
}

// 顶栏常驻：左"书库"、右"导入"，下面是书单
#[gpui::test]
fn shelf_has_a_header_with_an_import_button(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_shelf(cx, 4, size(px(1280.), px(720.)));

    let header = cx.debug_bounds("shelf-header").expect("顶栏没画出来");
    let grid = cx.debug_bounds("shelf-grid").expect("书单区没画出来");
    assert!(
        grid.origin.y >= header.origin.y + header.size.height,
        "书单区压到顶栏上了"
    );
    assert!(
        cx.debug_bounds("shelf-import").is_some(),
        "导入按钮没画出来"
    );
    assert!(cx.debug_bounds("book-1").is_some(), "第一张卡片没画出来");
    assert!(
        cx.debug_bounds("shelf-empty").is_none(),
        "有书的时候不该出现空态"
    );
}

// 书单区占满整行（不再给滚动条留那条窄列）：1280 宽下第一行摆 5 张，且宽度吃满窗口
#[gpui::test]
fn shelf_grid_uses_the_full_width(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_shelf(cx, 8, size(px(1280.), px(720.)));

    let grid = cx.debug_bounds("shelf-grid").expect("书单区没画出来");
    let first = cx.debug_bounds("book-1").expect("第一张卡片没画出来");
    let fifth = cx.debug_bounds("book-5").expect("第五张卡片没画出来");
    let sixth = cx.debug_bounds("book-6").expect("第六张卡片没画出来");

    assert_eq!(first.origin.y, fifth.origin.y, "前五张应该在同一行里");
    assert!(sixth.origin.y > fifth.origin.y, "第六张应该换到下一行");
    assert!(
        (f32::from(grid.size.width) - 1280.).abs() < 1.,
        "书单区没占满窗口宽：{}",
        grid.size.width
    );
}

// 滚动交给 gpui 的滚动容器：偏移存在 ScrollHandle 里，滚动内容才带得动底部内边距
#[gpui::test]
fn shelf_scrolls_through_the_native_handle(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_shelf(cx, 30, size(px(1280.), px(560.)));
    let grid = cx.debug_bounds("shelf-grid").expect("书单区没画出来");

    let max = cx.read(|app| handle.read(app).ok().unwrap().scroll_handle().max_offset());
    // 30 本 5 列 = 6 行；内容高 = 上内边距 + 行 × CARD_H + 行距 + 底部内边距
    let rows = 6.;
    let content_h = feature::shelf::PAD_TOP
        + rows * feature::shelf::CARD_H
        + (rows - 1.) * feature::shelf::GAP
        + feature::shelf::BOTTOM_PAD;
    assert!(
        (f32::from(max.y) - (content_h - f32::from(grid.size.height))).abs() < 1.5,
        "可滚动距离把底部内边距漏掉了：{} vs {}",
        max.y,
        content_h - f32::from(grid.size.height)
    );

    handle
        .update(&mut cx.cx, |view, _window, _cx| {
            view.scroll_handle()
                .set_offset(gpui::point(px(0.), px(-200.)));
        })
        .ok();
    cx.run_until_parked();

    assert_eq!(
        cx.read(|app| handle.read(app).ok().unwrap().scroll()),
        200.,
        "滚动偏移没记住"
    );
}

// 空库：只有一句占位，展示区和滚动条区都不出现
#[gpui::test]
fn shelf_without_books_shows_only_a_placeholder(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_shelf(cx, 0, size(px(1280.), px(720.)));

    assert!(cx.debug_bounds("shelf-empty").is_some(), "空态没画出来");
    assert!(cx.debug_bounds("shelf-grid").is_none(), "空库不该有书单区");
    assert!(cx.debug_bounds("shelf-import").is_some(), "空库也要能导入");
}

// 超长书名最多占两行：书名带高度固定，长书名也不许把封面撑变形
#[gpui::test]
fn shelf_clamps_a_long_title_to_two_lines(cx: &mut TestAppContext) {
    let books = vec![
        BookEntry {
            id: BookId::derive(1, 1024),
            title: "短".into(),
            chapters: 3,
            bytes: 12 * 1024,
        },
        BookEntry {
            id: BookId::derive(2, 1024),
            title: "一个非常非常长的书名用来测试两行截断".repeat(4),
            chapters: 9,
            bytes: 88 * 1024,
        },
    ];
    let (_handle, mut cx) = open_shelf_with(cx, books, size(px(1280.), px(720.)));

    let short = cx.debug_bounds("book-1-title").expect("短书名没画出来");
    let long = cx.debug_bounds("book-2-title").expect("长书名没画出来");

    // 书名带是两行的固定高度：长书名再长也不该改变这块的高度
    let two_lines = feature::shelf::TITLE_H;
    assert!(
        (f32::from(short.size.height) - two_lines).abs() < 0.5,
        "短书名的带子高度不对：{}",
        short.size.height
    );
    assert!(
        (f32::from(long.size.height) - two_lines).abs() < 0.5,
        "长书名把书名带撑高了：{}",
        long.size.height
    );

    let cover = cx.debug_bounds("book-2-cover").expect("封面没画出来");
    assert!(
        long.origin.y + long.size.height <= cover.origin.y + cover.size.height,
        "书名溢出封面"
    );
    assert_eq!(
        cx.debug_bounds("book-1").unwrap().size.height,
        cx.debug_bounds("book-2").unwrap().size.height,
        "书名长短不该影响卡片高度"
    );
}

// 书单底部留内边距：滚到底时最后一行下面有空隙，滚到顶上时照旧被窗口底边裁掉
#[gpui::test]
fn shelf_leaves_a_gap_below_the_last_row_at_the_bottom(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_shelf(cx, 60, size(px(1280.), px(560.)));
    let grid = cx.debug_bounds("shelf-grid").expect("书单区没画出来");
    let first = cx.debug_bounds("book-1").expect("第一张卡片没画出来");
    assert!(
        f32::from(first.origin.y - grid.origin.y) <= 16.,
        "视口在顶部时上方不该多出留白"
    );

    // 滚到底之后还能再往下走 `BOTTOM_PAD`：这段空隙就是底部内边距
    let max = cx.read(|app| handle.read(app).ok().unwrap().scroll_handle().max_offset());
    // 60 本 5 列 = 12 行
    let rows = 12.;
    let content_h = feature::shelf::PAD_TOP
        + rows * feature::shelf::CARD_H
        + (rows - 1.) * feature::shelf::GAP
        + feature::shelf::BOTTOM_PAD;
    assert!(
        (f32::from(max.y) - (content_h - f32::from(grid.size.height))).abs() < 1.5,
        "滚到底的距离和内容高对不上，底部内边距多半没算进去：{} vs {}",
        max.y,
        content_h - f32::from(grid.size.height)
    );
}

// 书库页面结构：封面画书名，封面下面一行账目，封面里没有书脊装饰
#[gpui::test]
fn shelf_card_puts_the_title_on_the_cover(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_shelf(cx, 4, size(px(1280.), px(720.)));

    let card = cx.debug_bounds("book-1").expect("卡片没画出来");
    let cover = cx.debug_bounds("book-1-cover").expect("封面没画出来");
    let title = cx.debug_bounds("book-1-title").expect("书名没画出来");
    assert!(
        (f32::from(cover.size.width) - f32::from(card.size.width)).abs() < 0.5,
        "封面应该和卡片一样宽"
    );
    assert!(
        title.origin.y >= cover.origin.y
            && title.origin.y + title.size.height <= cover.origin.y + cover.size.height,
        "书名跑到封面外面了"
    );
    assert!(
        f32::from(card.size.height) - f32::from(cover.size.height) > 0.,
        "封面下面应该还有一行账目"
    );
}

#[gpui::test]
fn clicking_the_scrim_dismisses_the_directory(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    open_reading_and_directory(&mut cx);

    // 遮罩中心落在面板右侧空白处
    let scrim = center_of(&mut cx, "directory-scrim");
    cx.simulate_click(scrim, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("directory-scrim").is_none(),
        "点外部没关掉目录"
    );
    assert!(
        cx.debug_bounds("reading-page").is_some(),
        "关掉目录后应仍在阅读页"
    );
    assert!(
        matches!(snapshot(&cx, handle).0, Route::Reading { chapter: 1, .. }),
        "关掉目录后应仍在第 1 章"
    );
}

// occlude 生效：点面板里面的空白不该把浮层关掉
#[gpui::test]
fn clicking_inside_the_panel_keeps_it_open(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_directory(&mut cx);

    let panel = cx.debug_bounds("directory-panel").expect("panel not drawn");
    let inside = gpui::point(
        panel.origin.x + panel.size.width - px(8.),
        panel.origin.y + px(8.),
    );
    cx.simulate_click(inside, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("directory-scrim").is_some(),
        "点面板内部不该关掉浮层（occlude 丢了）"
    );
}

// 打开时给了焦点，Esc 才能收到
#[gpui::test]
fn escape_closes_the_directory(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_directory(&mut cx);
    assert!(cx.debug_bounds("directory-scrim").is_some(), "目录没打开");

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("directory-scrim").is_none(),
        "Esc 没关掉目录（多半是打开时没给焦点）"
    );
    assert!(
        cx.debug_bounds("reading-page").is_some(),
        "关掉目录后应仍在阅读页"
    );
}

// 胶囊里的"纸张"打开纸样面板，并把胶囊让开
#[gpui::test]
fn bar_paper_opens_the_picker(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);

    let target = center_of(&mut cx, "reader-paper");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("paper-picker").is_some(),
        "点纸张没开纸样面板"
    );
    assert!(
        cx.debug_bounds("reader-bar").is_none(),
        "开纸样面板时胶囊该让位"
    );
    // 三张纸都得在，缺一张就说明预设列表和画面脱钩了
    for code in ["graphite", "sepia", "rice"] {
        let id = match code {
            "graphite" => "paper-graphite",
            "sepia" => "paper-sepia",
            _ => "paper-rice",
        };
        assert!(cx.debug_bounds(id).is_some(), "{} 的纸样没画出来", code);
    }
}

// 选中一张纸：面板收起，阅读页换成那张纸，纸纹层重新铺
#[gpui::test]
fn picking_a_paper_repaints_the_page(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);
    let target = center_of(&mut cx, "reader-paper");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert_eq!(paper_of(&cx, handle), PaperKind::Graphite, "默认该是石墨");

    let target = center_of(&mut cx, "paper-rice");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert_eq!(paper_of(&cx, handle), PaperKind::Rice, "选了宣纸没生效");
    assert!(
        cx.debug_bounds("paper-picker").is_none(),
        "选完纸面板该收起"
    );
    assert!(cx.debug_bounds("paper-grain").is_some(), "纸纹层没画出来");
    assert!(
        cx.debug_bounds("reading-page").is_some(),
        "换纸不该离开阅读页"
    );
}

// 换纸不属于路由：跳章之后还是同一张纸
#[gpui::test]
fn paper_survives_chapter_jumps(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);
    let target = center_of(&mut cx, "reader-paper");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "paper-sepia");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(paper_of(&cx, handle), PaperKind::Sepia);

    // 选完纸胶囊与面板都收了，重新叫出胶囊再开目录
    let target = center_of(&mut cx, "zone-center");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "reader-directory");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let target = center_of(&mut cx, "chapter-2");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert_eq!(
        paper_of(&cx, handle),
        PaperKind::Sepia,
        "跳章把纸重置了，说明纸被当成路由参数"
    );
}

// 点纸样面板外面能收起
#[gpui::test]
fn clicking_outside_the_picker_dismisses_it(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);
    let target = center_of(&mut cx, "reader-paper");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("paper-picker").is_some());

    let clear = center_of(&mut cx, "paper-picker-clear");
    cx.simulate_click(clear, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("paper-picker").is_none(),
        "点空白处没收起纸样面板"
    );
}

// 退场要真播完才移除。这条不开 reduce_motion，走默认路径
#[gpui::test]
fn closing_the_directory_waits_for_the_animation(cx: &mut TestAppContext) {
    let handle = cx.open_window(size(px(1280.), px(720.)), Root::new);
    let mut cx = VisualTestContext::from_window(handle.into(), cx);
    cx.run_until_parked();

    // 书卡位置固定，热区铺满整个阅读区，都不受动画影响
    let target = center_of(&mut cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "zone-center");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "reader-directory");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("directory-scrim").is_some(), "目录没打开");

    let scrim = center_of(&mut cx, "directory-scrim");
    cx.simulate_click(scrim, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("directory-scrim").is_some(),
        "点遮罩应先进退场动画，不该立即消失"
    );

    cx.executor()
        .advance_clock(Duration::from_millis(DirectoryView::CLOSE_MS + 40));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("directory-scrim").is_none(),
        "动画时长到了，浮层应该被移除"
    );
    assert!(cx.debug_bounds("reading-page").is_some(), "应仍在阅读页");
}

// (书, 章号, 段数)：验证"数据真的进了视图"，而不只是路由变了
fn reading_state(
    cx: &VisualTestContext,
    handle: WindowHandle<Root>,
) -> (Option<BookId>, u32, usize) {
    cx.read(|app| {
        let view = handle.read(app).expect("root is gone").reading().read(app);
        (view.book(), view.chapter(), view.paragraph_count())
    })
}

fn toc_len(cx: &VisualTestContext, handle: WindowHandle<Root>) -> usize {
    cx.read(|app| {
        let root = handle.read(app).expect("root is gone");
        let Route::Reading { book, .. } = &root.route() else {
            panic!("不在阅读页");
        };
        root.library().store().toc(book).len()
    })
}

fn opening_directory_len(cx: &VisualTestContext, handle: WindowHandle<Root>) -> usize {
    cx.read(|app| {
        let root = handle.read(app).expect("root is gone");
        root.overlays()
            .directory
            .entity()
            .expect("目录没打开")
            .read(app)
            .entry_count()
    })
}

// 书库列的是数据源里的书，不是写死的三本
#[gpui::test]
fn shelf_lists_every_book_from_the_store(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);

    let expected = cx.read(|app| {
        handle
            .read(app)
            .expect("root is gone")
            .library()
            .entries()
            .len()
    });
    assert_eq!(
        cx.read(|app| handle
            .read(app)
            .expect("root is gone")
            .shelf()
            .read(app)
            .book_count()),
        expected,
        "书库条数和数据源对不上"
    );
    assert!(cx.debug_bounds("book-1").is_some(), "第一张卡没画出来");
    assert!(cx.debug_bounds("book-4").is_some(), "第四张卡没画出来");
}

// 进阅读页那一刻，正文就该是第 1 章的真文本
#[gpui::test]
fn reading_page_carries_the_first_chapter_text(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    let target = center_of(&mut cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let (book, chapter, paragraphs) = reading_state(&cx, handle);
    assert!(book.is_some(), "阅读页没拿到书");
    assert_eq!(chapter, 1, "新开的书应停在第 1 章");
    assert!(paragraphs >= 3, "正文没铺进来，只有 {paragraphs} 段");
    assert!(
        cx.debug_bounds("reading-column").is_some(),
        "正文栏没画出来"
    );
}

// 目录条数必须等于这本书的 toc，多一条就是还在用占位
#[gpui::test]
fn directory_lists_the_real_toc(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    open_reading_and_directory(&mut cx);

    assert_eq!(
        opening_directory_len(&cx, handle),
        toc_len(&cx, handle),
        "目录条数和 toc 对不上"
    );
    assert!(cx.debug_bounds("chapter-1").is_some(), "第 1 章不在目录里");
}

// 跳章换的是正文：章号变、段数变、栏还在
#[gpui::test]
fn jumping_a_chapter_swaps_the_text(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    open_reading_and_directory(&mut cx);

    let before = reading_state(&cx, handle).2;

    let target = center_of(&mut cx, "chapter-3");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let (_, chapter, after) = reading_state(&cx, handle);
    assert_eq!(chapter, 3);
    assert_ne!(after, before, "跳了章但正文没换");
    assert!(cx.debug_bounds("reading-column").is_some(), "正文栏丢了");
}

// 正文占满宽度，只留内边距：不为不同窗口尺寸做栏宽适配
#[gpui::test]
fn the_column_fills_the_width_with_padding_only(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    let target = center_of(&mut cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let page = cx.debug_bounds("reading-page").expect("阅读页没画出来");
    let column = cx.debug_bounds("reading-column").expect("正文栏没画出来");
    assert!(
        (column.origin.x - px(40.)).abs() < px(1.),
        "左边距不是 40（x = {}）",
        column.origin.x
    );
    assert!(
        (page.size.width - column.size.width - px(80.)).abs() < px(1.),
        "正文栏没铺满：栏宽 {} / 窗口 {}",
        column.size.width,
        page.size.width
    );
}

// 点中间热区出来的是两颗胶囊：上面放操作，下面放整本进度
#[gpui::test]
fn center_zone_opens_both_pills(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);

    let top = cx.debug_bounds("reader-bar").expect("上面那颗没出来");
    let bottom = cx
        .debug_bounds("reader-bar-progress")
        .expect("进度那颗没出来");
    assert!(top.origin.y < bottom.origin.y, "进度胶囊应该在上面那颗下面");
    assert!(
        bottom.origin.y + bottom.size.height <= px(720.),
        "进度胶囊掉到窗口外面了"
    );
}

// 进度按字节算：章越往后越大，且章内翻页也会缓慢前进
#[gpui::test]
fn progress_tracks_bytes_not_chapters(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    let book = first_book(&cx, handle);
    jump_to_chapter(&mut cx, handle, book.clone(), 1);
    let first = reading_percent(&cx, handle);

    jump_to_chapter(&mut cx, handle, book, 3);
    let third = reading_percent(&cx, handle);
    assert!(
        third > first,
        "第 3 章的进度该比第 1 章大：{first} -> {third}"
    );
    assert!(
        (0.05..0.95).contains(&third),
        "第 3 章不该落在两端，实际 {third}"
    );
}

fn first_book(cx: &VisualTestContext, handle: WindowHandle<Root>) -> BookId {
    cx.read(|app| {
        handle
            .read(app)
            .expect("root is gone")
            .library()
            .entries()
            .first()
            .expect("store has no books")
            .id
            .clone()
    })
}

fn reading_percent(cx: &VisualTestContext, handle: WindowHandle<Root>) -> f32 {
    cx.read(|app| {
        handle
            .read(app)
            .expect("root is gone")
            .reading()
            .read(app)
            .progress_percent()
    })
}

// (窗口顶部行号, 已量到的行数, 一屏行数, 顶部行首字节)
fn view_pos(cx: &VisualTestContext, handle: WindowHandle<Root>) -> (usize, usize, usize, u32) {
    cx.read(|app| {
        let view = handle.read(app).expect("root is gone").reading().read(app);
        (
            view.window().row_start,
            view.row_count(),
            view.window().row_count,
            view.top_byte(),
        )
    })
}

// 左右热区翻页：右热区往后、左热区往前，到边界就停
#[gpui::test]
fn side_zones_turn_pages(cx: &mut TestAppContext) {
    // 矮窗口让一屏只放两行，短章也能翻好几屏
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
    let (book, chapter) = longest_chapter(&cx, handle);
    jump_to_chapter(&mut cx, handle, book, chapter);

    let (start, total, step, _) = view_pos(&cx, handle);
    assert_eq!(start, 0, "进章应从第一行开始");
    assert!(total > step * 2, "这一章只量到 {total} 行，测不出翻页");

    let right = center_of(&mut cx, "zone-right");
    cx.simulate_click(right, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(view_pos(&cx, handle).0, step, "点右热区没往下走一屏");
    // 热区必须 occlude：否则同一次 mouse_down 会连中间热区一起触发，顺手把胶囊叫出来
    assert!(
        cx.debug_bounds("reader-bar").is_none(),
        "点边侧热区不该弹出胶囊"
    );

    let left = center_of(&mut cx, "zone-left");
    cx.simulate_click(left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(view_pos(&cx, handle).0, 0, "点左热区没翻回上一屏");
}

// 找一个足够长的一章：短章一翻页就换章，测不出"章内翻页"本身
fn longest_chapter(cx: &VisualTestContext, handle: WindowHandle<Root>) -> (BookId, u32) {
    cx.read(|app| {
        let root = handle.read(app).expect("root is gone");
        let book = root.library().entries()[3].id.clone();
        let toc = root.library().store().toc(&book);
        let mut best = (1u32, 0usize);
        for entry in toc {
            let number = entry.number;
            if let Some(chapter) = root.library().store().chapter(&book, number) {
                let len = (chapter.body.end - chapter.body.start) as usize;
                if len > best.1 {
                    best = (number, len);
                }
            }
        }
        (book, best.0)
    })
}

// 直接改路由，省掉"点卡片 → 点目录"两步
fn jump_to_chapter(
    cx: &mut VisualTestContext,
    handle: WindowHandle<Root>,
    book: BookId,
    chapter: u32,
) {
    handle
        .update(&mut cx.cx, |root, window, cx| {
            root.replace(Route::Reading { book, chapter }, cx);
            // 真机上"进阅读页"是由点击触发的，会顺手把焦点收到 Root；测试里要自己补
            window.focus(root.focus_handle(), cx);
        })
        .ok();
    cx.run_until_parked();
}

// 换章要回到第一屏：行号是"这一章的第几行"，不能跨章沿用
#[gpui::test]
fn changing_chapter_resets_the_window(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
    let (book, chapter) = longest_chapter(&cx, handle);
    jump_to_chapter(&mut cx, handle, book.clone(), chapter);

    let right = center_of(&mut cx, "zone-right");
    cx.simulate_click(right, Modifiers::none());
    cx.run_until_parked();
    assert!(view_pos(&cx, handle).0 > 0, "没翻页，后面的断言没意义");

    jump_to_chapter(&mut cx, handle, book, 1);

    assert_eq!(view_pos(&cx, handle).0, 0, "换章后行号没归零");
}

// 页边界要落在"上内边距 + 整行"处：裁早了少一行，裁晚了会漏到页外
#[gpui::test]
fn the_page_is_clipped_at_its_bottom_padding(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    let target = center_of(&mut cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let body = cx.debug_bounds("zone-center").expect("正文区没画出来");
    let clip = cx.debug_bounds("reading-clip").expect("页边界容器没画出来");
    // 裁切框从正文区顶部下移了上内边距，所以要量它的下边缘
    let clip_bottom =
        f32::from(clip.origin.y) - f32::from(body.origin.y) + f32::from(clip.size.height);
    let expected = cx.read(|app| {
        handle
            .read(app)
            .expect("root is gone")
            .reading()
            .read(app)
            .page_height()
    });
    assert!(
        clip_bottom <= f32::from(body.size.height) + 1.,
        "页下边缘 {clip_bottom} 超过了正文区 {}",
        f32::from(body.size.height)
    );
    assert!(
        (clip_bottom - expected).abs() < 1.,
        "页下边缘 {clip_bottom} 该正好等于 上内边距 + 整行 {expected}"
    );
}

// 段落的真实几何必须等于它在行表里的位置：段高按行数算，段间留白算一行。
// 少算一行，画面就会比模型往上跑，最后一整行被裁掉（曾经就是这么出 bug 的）
#[gpui::test]
fn paragraph_geometry_matches_the_row_table(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    let target = center_of(&mut cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let clip = cx.debug_bounds("reading-clip").expect("页边界容器没画出来");
    let (line_px, row_start, rows, starts) = cx.read(|app| {
        let view = handle.read(app).expect("root is gone").reading().read(app);
        let starts = (0..view.paragraph_count())
            .map(|index| view.paragraph_start(index))
            .collect::<Vec<_>>();
        (
            view.line_px(),
            view.window().row_start,
            view.row_bytes().to_vec(),
            starts,
        )
    });

    let clip_top = f32::from(clip.origin.y);
    let mut checked = 0;
    for (index, start) in starts.iter().enumerate() {
        let Some(row) = rows.iter().position(|byte| byte == start) else {
            // 这一屏还没量到它
            break;
        };
        let next = starts
            .iter()
            .skip(index + 1)
            .find_map(|byte| rows.iter().position(|row| row == byte))
            .unwrap_or(rows.len());

        let selector: &'static str = Box::leak(format!("para-{index}").into_boxed_str());
        let bounds = cx.debug_bounds(selector).expect("段落没画出来");
        let top = f32::from(bounds.origin.y) - clip_top;
        let expected_top = (row as f32 - row_start as f32) * line_px;
        assert!(
            (top - expected_top).abs() < 1.,
            "第 {index} 段顶部在 {top}，行表算出来是 {expected_top}"
        );
        let height = f32::from(bounds.size.height);
        let expected_height = (next - row) as f32 * line_px;
        assert!(
            (height - expected_height).abs() < 1.,
            "第 {index} 段高 {height}，行表算出来是 {expected_height}"
        );
        checked += 1;
    }
    assert!(checked >= 3, "只核对了 {checked} 段，测不出几何错位");
}

// 浮层关掉之后，焦点不能留在一个已经不存在的元素上：
// 那样键盘事件会落到窗口根节点，翻页快捷键就"有时"失灵
#[gpui::test]
fn shortcuts_survive_an_overlay_closing(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
    let (book, chapter) = longest_chapter(&cx, handle);
    jump_to_chapter(&mut cx, handle, book, chapter);
    let (start, _, step, _) = view_pos(&cx, handle);

    // 胶囊 → 字号浮层：浮层会主动把焦点抢过去
    let target = center_of(&mut cx, "zone-center");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "reader-font");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("font-picker").is_some(), "字号浮层没打开");

    // 点遮罩左上角关掉它，等退场动画走完，浮层真被移除
    let clear = cx.debug_bounds("font-picker-clear").expect("遮罩没画出来");
    cx.simulate_click(
        gpui::point(clear.origin.x + px(6.), clear.origin.y + px(6.)),
        Modifiers::none(),
    );
    cx.run_until_parked();
    cx.executor()
        .advance_clock(Duration::from_millis(FontSizePicker::CLOSE_MS + 40));
    cx.run_until_parked();
    assert!(cx.debug_bounds("font-picker").is_none(), "字号浮层没被移除");

    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert_eq!(
        view_pos(&cx, handle).0,
        start + step,
        "浮层关掉之后快捷键就翻不动了"
    );
}

// 键盘翻页：左右方向键与 A/D 都要能用，且不能在书库页瞎翻
#[gpui::test]
fn keyboard_keys_turn_pages(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));

    // 书库页按键不该有任何反应
    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("shelf-page").is_some(),
        "书库页被按键带走了"
    );

    let (book, chapter) = longest_chapter(&cx, handle);
    jump_to_chapter(&mut cx, handle, book, chapter);
    let (start, total, step, _) = view_pos(&cx, handle);
    assert!(total > step * 2, "这一章不够长，测不出按键翻页");

    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    assert_eq!(view_pos(&cx, handle).0, start + step, "方向键右没翻页");

    cx.simulate_keystrokes("d");
    cx.run_until_parked();
    assert_eq!(view_pos(&cx, handle).0, start + step * 2, "D 没翻页");

    cx.simulate_keystrokes("left");
    cx.run_until_parked();
    assert_eq!(view_pos(&cx, handle).0, start + step, "方向键左没翻回去");

    cx.simulate_keystrokes("a");
    cx.run_until_parked();
    assert_eq!(view_pos(&cx, handle).0, start, "A 没翻回去");

    // 按键翻页也不该顺手弹出胶囊
    assert!(
        cx.debug_bounds("reader-bar").is_none(),
        "按键翻页不该弹出胶囊"
    );
}

// 翻到章末再往后：进下一章的第一屏，历史栈不增长（返回仍回书库）
#[gpui::test]
fn the_last_screen_leads_into_the_next_chapter(cx: &mut TestAppContext) {
    // 矮窗口（200 高）里书库的卡片会被裁掉，点不到，所以直接开第一本书
    let (handle, mut cx) = open_first_book(cx, size(px(1280.), px(200.)));

    // 一路往后翻，直到换章（矮窗口一屏两行，章一长就要翻很多次）
    let mut guard = 0;
    loop {
        let right = center_of(&mut cx, "zone-right");
        cx.simulate_click(right, Modifiers::none());
        cx.run_until_parked();
        guard += 1;
        let chapter_number = match snapshot(&cx, handle).0 {
            Route::Reading { chapter, .. } => chapter,
            Route::Shelf => panic!("翻页翻回书库了"),
        };
        if chapter_number == 2 {
            break;
        }
        assert!(guard < 500, "翻了 {guard} 次还没换章");
    }

    let (start, _, _, top) = view_pos(&cx, handle);
    assert_eq!(start, 0, "进下一章应从第一行开始");
    // 章内第 0 字节可能不是第 0 个字符（正文开头常有空行），所以比的是"第一行的行首"
    let first_row = cx.read(|app| {
        let view = handle.read(app).expect("root is gone").reading().read(app);
        view.row_bytes().first().copied().unwrap_or(0)
    });
    assert_eq!(top, first_row, "进下一章顶部应是章内第一行的行首");
    assert_eq!(
        history_len(&cx, handle),
        2,
        "翻页换章不该往历史里压新的一项"
    );
}

// 在章首往回翻：进上一章的最后一屏（底对齐），而不是上一章开头
#[gpui::test]
fn going_back_lands_on_the_last_screen_of_the_previous_chapter(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_first_book(cx, size(px(1280.), px(200.)));

    // 先翻到第 2 章
    loop {
        let right = center_of(&mut cx, "zone-right");
        cx.simulate_click(right, Modifiers::none());
        cx.run_until_parked();
        if matches!(snapshot(&cx, handle).0, Route::Reading { chapter: 2, .. }) {
            break;
        }
    }

    let left = center_of(&mut cx, "zone-left");
    cx.simulate_click(left, Modifiers::none());
    cx.run_until_parked();

    assert!(
        matches!(snapshot(&cx, handle).0, Route::Reading { chapter: 1, .. }),
        "章首往回翻没回到上一章"
    );
    let (start, total, step, top) = view_pos(&cx, handle);
    assert!(top > 0, "回到上一章应落在末尾，而不是第 0 字节");
    // 落点必须是"顺读时的最后一屏"：按同一套步进取整，
    // 这样末尾那几行留白的短页也能原样回来（A → B → A 画面一致）
    let expected = total.saturating_sub(1) / step * step;
    assert_eq!(
        start, expected,
        "上一章没落在最后一屏：start={start}, total={total}, step={step}"
    );
}

// 章末短页要能原样回来：末尾只有几行、其余留白，翻过去再翻回来还是同一屏
#[gpui::test]
fn a_short_tail_page_survives_the_round_trip(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(300.)));
    let (book, chapter) = longest_chapter(&cx, handle);
    jump_to_chapter(&mut cx, handle, book, chapter);

    let (_, total, step, _) = view_pos(&cx, handle);
    assert!(step >= 2, "一屏只有 {step} 行，测不出尾页");
    assert!(total > step, "这一章还不够一屏，没有尾页");
    assert_ne!(
        total % step,
        0,
        "这一章正好整除，没有短尾页（{total} % {step}）"
    );

    // 一路往后翻进下一章，记下上一章最后那一屏
    let mut guard = 0;
    loop {
        let right = center_of(&mut cx, "zone-right");
        cx.simulate_click(right, Modifiers::none());
        cx.run_until_parked();
        guard += 1;
        let now = snapshot(&cx, handle).0;
        assert!(matches!(now, Route::Reading { .. }), "翻页翻回书库了");
        if matches!(now, Route::Reading { chapter: c, .. } if c != chapter) {
            break;
        }
        assert!(guard < 30, "翻了 {guard} 次还没换章");
    }

    let left = center_of(&mut cx, "zone-left");
    cx.simulate_click(left, Modifiers::none());
    cx.run_until_parked();

    let (start, total, step, _) = view_pos(&cx, handle);
    let expected = total.saturating_sub(1) / step * step;
    assert_eq!(
        start, expected,
        "回程没落在同一屏：start={start}, expected={expected}"
    );
    // 尾页只有几行：窗口起点之后的行数应当少于整屏（除非正好整除）
    assert!(
        total - start <= step,
        "尾页本该只剩几行，实际 start={start}, total={total}"
    );
}

fn font_size_of(cx: &VisualTestContext, handle: WindowHandle<Root>) -> f32 {
    cx.read(|app| {
        handle
            .read(app)
            .expect("root is gone")
            .reading()
            .read(app)
            .font_size()
    })
}

// 胶囊里的"字号"打开滑杆面板，并把胶囊让开
#[gpui::test]
fn bar_font_button_opens_the_picker(cx: &mut TestAppContext) {
    let (_handle, mut cx) = open_app(cx);
    open_reading_and_bar(&mut cx);

    let target = center_of(&mut cx, "reader-font");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("font-picker").is_some(),
        "点字号没开滑杆面板"
    );
    assert!(cx.debug_bounds("font-slider").is_some(), "滑杆没画出来");
    assert!(cx.debug_bounds("font-value").is_some(), "字号数值没画出来");
    assert!(
        cx.debug_bounds("reader-bar").is_none(),
        "开字号面板时胶囊该让位"
    );
}

// 拖到滑杆最右边：字号拉到上限，正文跟着重排（行数变多），面板不关
#[gpui::test]
fn dragging_the_slider_changes_the_font_size(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(420.)));
    let target = center_of(&mut cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let first_row_bytes = cx.read(|app| {
        let view = handle.read(app).expect("root is gone").reading().read(app);
        let rows = view.row_bytes();
        rows.get(1).copied().unwrap_or(0)
    });
    assert_eq!(font_size_of(&cx, handle), FONT_SIZE_DEFAULT, "默认字号不对");

    let target = center_of(&mut cx, "zone-center");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "reader-font");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let slider = cx.debug_bounds("font-slider").expect("滑杆没画出来");
    let far_right = gpui::point(
        slider.origin.x + slider.size.width - px(2.),
        slider.origin.y + slider.size.height / 2.,
    );
    cx.simulate_click(far_right, Modifiers::none());
    cx.run_until_parked();

    assert_eq!(font_size_of(&cx, handle), 28., "拖到最右应该是最大字号");
    // 一行能装的字节变少，就说明整章按新字号重排了
    let row_bytes = cx.read(|app| {
        let view = handle.read(app).expect("root is gone").reading().read(app);
        view.row_bytes().to_vec()
    });
    assert!(
        row_bytes.len() > 1 && row_bytes[1] < first_row_bytes,
        "字号变大后每行该变短（重排没发生）：首行 {first_row_bytes} -> {}",
        row_bytes.get(1).copied().unwrap_or(0)
    );
    assert!(
        cx.debug_bounds("font-picker").is_some(),
        "调字号时面板不该自动关"
    );
}

// 改字号要保住"正在读的那一行"：锚点是窗口顶部行首，重排后顶部字节不能变
#[gpui::test]
fn changing_the_font_keeps_the_top_line(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(200.)));
    let (book, chapter) = longest_chapter(&cx, handle);
    jump_to_chapter(&mut cx, handle, book, chapter);

    // 先翻两屏，让顶部字节离开章首，否则"保位"和"回章首"分不出来
    for _ in 0..2 {
        let right = center_of(&mut cx, "zone-right");
        cx.simulate_click(right, Modifiers::none());
        cx.run_until_parked();
    }
    let top_before = view_pos(&cx, handle).3;
    assert!(top_before > 0, "没翻走，测不出保位");

    let target = center_of(&mut cx, "zone-center");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "reader-font");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let slider = cx.debug_bounds("font-slider").expect("滑杆没画出来");
    cx.simulate_click(
        gpui::point(
            slider.origin.x + slider.size.width - px(2.),
            slider.origin.y + slider.size.height / 2.,
        ),
        Modifiers::none(),
    );
    cx.run_until_parked();

    assert_eq!(font_size_of(&cx, handle), 28., "字号没改成");
    let (start, _, _, top) = view_pos(&cx, handle);
    // 新字号下整页起点只能落在行首，所以要求"老的首行仍在这一页的第一行里"
    let next_top = cx.read(|app| {
        let view = handle.read(app).expect("root is gone").reading().read(app);
        view.row_bytes().get(start + 1).copied().unwrap_or(u32::MAX)
    });
    assert!(
        top <= top_before && top_before < next_top,
        "改字号后那一行被挤出了页面：{top_before} 不在 [{top}, {next_top})"
    );
    assert!(start > 0, "改字号后行号被归零了，等于回到章首");
}

// 拖动过程里不重排：只在停手（120ms）之后才提交，否则每一像素都重排一次整章
#[gpui::test]
fn font_size_is_throttled_while_dragging(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    let target = center_of(&mut cx, "book-1");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let target = center_of(&mut cx, "zone-center");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();
    let target = center_of(&mut cx, "reader-font");
    cx.simulate_click(target, Modifiers::none());
    cx.run_until_parked();

    let slider = cx.debug_bounds("font-slider").expect("滑杆没画出来");
    let start = gpui::point(
        slider.origin.x + px(4.),
        slider.origin.y + slider.size.height / 2.,
    );
    let far_right = gpui::point(
        slider.origin.x + slider.size.width - px(2.),
        slider.origin.y + slider.size.height / 2.,
    );

    // 按住并拖到最右，但不松手：这时正文还不该重排
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(far_right, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        font_size_of(&cx, handle),
        FONT_SIZE_DEFAULT,
        "拖动过程中就重排了（节流没生效）"
    );

    // 停手 120ms 之后才提交
    cx.executor().advance_clock(Duration::from_millis(
        feature::font_size_picker::COMMIT_DELAY_MS + 40,
    ));
    cx.run_until_parked();
    assert_eq!(font_size_of(&cx, handle), 28., "停手后没提交字号");
}

// 窗口缩放不经过任何状态变更：必须靠 bounds 观察者把行表作废、以顶部行首重排
#[gpui::test]
fn resizing_the_window_reflows_and_keeps_the_top_line(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(420.)));
    let (book, chapter) = longest_chapter(&cx, handle);
    jump_to_chapter(&mut cx, handle, book, chapter);

    // 先翻一屏，让顶部离开章首
    let right = center_of(&mut cx, "zone-right");
    cx.simulate_click(right, Modifiers::none());
    cx.run_until_parked();
    let (_, total_before, _, top_before) = view_pos(&cx, handle);
    let clip_before = cx
        .debug_bounds("reading-clip")
        .expect("页边界没画")
        .size
        .height;
    assert!(top_before > 0, "没翻走，测不出保位");

    // 缩窄变矮：行宽和每屏行数都该跟着变
    cx.simulate_resize(size(px(900.), px(300.)));
    cx.run_until_parked();

    let clip_after = cx
        .debug_bounds("reading-clip")
        .expect("页边界没画")
        .size
        .height;
    assert!(
        clip_after < clip_before,
        "窗口变矮后页边界没跟着缩：{clip_before} -> {clip_after}"
    );
    let (start_after, total_after, step_after, top_after) = view_pos(&cx, handle);
    assert_ne!(
        (total_after, step_after),
        (total_before, 0),
        "行表没按新宽度重排"
    );
    // 顶部仍是"那一行"：新行表里包含旧顶部字节的那一行
    let next_top = cx.read(|app| {
        let view = handle.read(app).expect("root is gone").reading().read(app);
        view.row_bytes()
            .get(start_after + 1)
            .copied()
            .unwrap_or(u32::MAX)
    });
    assert!(
        top_after <= top_before && top_before < next_top,
        "缩放后那一行被挤掉了：{top_before} 不在 [{top_after}, {next_top})"
    );
}

// 胶囊开着时翻页，进度必须实时跟着走（gpui 没有数据绑定，得显式推）
#[gpui::test]
fn the_progress_pill_follows_page_turns(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app_sized(cx, size(px(1280.), px(300.)));
    let (book, chapter) = longest_chapter(&cx, handle);
    jump_to_chapter(&mut cx, handle, book, chapter);

    let center = center_of(&mut cx, "zone-center");
    cx.simulate_click(center, Modifiers::none());
    cx.run_until_parked();
    let before = bar_percent(&cx, handle);

    cx.simulate_keystrokes("right");
    cx.run_until_parked();
    let after = bar_percent(&cx, handle);
    assert!(after > before, "翻页后胶囊的进度没变：{before} -> {after}");
    assert!(
        cx.debug_bounds("reader-bar-progress").is_some(),
        "胶囊被关掉了"
    );
}

fn bar_percent(cx: &VisualTestContext, handle: WindowHandle<Root>) -> f32 {
    cx.read(|app| {
        let root = handle.read(app).expect("root is gone");
        let bar = root.overlays().bar.entity().expect("capsule is not open");
        bar.read(app).percent()
    })
}

// 导入的测试素材：在系统临时目录写一个 txt，跑完删掉
struct TempTxt(PathBuf);

impl TempTxt {
    fn write(name: &str, bytes: &[u8]) -> Self {
        let dir = std::env::temp_dir().join("txt-rs-import");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        std::fs::write(&path, bytes).expect("临时文件要能写");
        Self(path)
    }

    fn path(&self) -> PathBuf {
        self.0.clone()
    }
}

impl Drop for TempTxt {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn shelf_book_count(cx: &VisualTestContext, handle: WindowHandle<Root>) -> usize {
    cx.read(|app| {
        handle
            .read(app)
            .expect("root is gone")
            .shelf()
            .read(app)
            .book_count()
    })
}

fn shelf_notice(cx: &VisualTestContext, handle: WindowHandle<Root>) -> Option<String> {
    cx.read(|app| {
        handle
            .read(app)
            .expect("root is gone")
            .shelf()
            .read(app)
            .notice()
            .map(|notice| notice.text().to_owned())
    })
}

// 点"导入"→ 平台弹框 → 给一个 GBK 文件：卡片要出现在书库上，回执要说清编码
#[gpui::test]
fn importing_a_gbk_file_adds_a_card_and_says_which_encoding(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    let before = shelf_book_count(&cx, handle);

    // GBK 的正文：不解码就会是一屏乱码，这条同时盯住"探测编码"这一步
    let text = "第一章 甲\n他在灯下读了一页书。\n第二章 乙\n又是一页。\n";
    let (bytes, _, _) = encoding_rs::GB18030.encode(text);
    let file = TempTxt::write("导入的gbk书.txt", &bytes);

    let import = center_of(&mut cx, "shelf-import");
    cx.simulate_click(import, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.cx.did_prompt_for_paths(), "点导入要先弹文件选择器");

    let path = file.path();
    cx.cx.simulate_path_prompt_response(|_| Some(vec![path]));
    cx.run_until_parked();

    assert_eq!(
        shelf_book_count(&cx, handle),
        before + 1,
        "书库没多出一本书"
    );
    let notice = shelf_notice(&cx, handle).expect("导入之后要有一句回执");
    assert!(notice.contains("已导入 1 本"), "{notice}");
    assert!(notice.contains("GB18030"), "{notice}");
    assert!(cx.debug_bounds("book-1").is_some(), "导入之后卡片要画出来");
}

// 取消选择不该留下任何痕迹：书本数量与回执都不变
#[gpui::test]
fn cancelling_the_file_prompt_changes_nothing(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    let before = shelf_book_count(&cx, handle);

    let import = center_of(&mut cx, "shelf-import");
    cx.simulate_click(import, Modifiers::none());
    cx.run_until_parked();

    cx.cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();

    assert_eq!(shelf_book_count(&cx, handle), before);
    assert!(
        shelf_notice(&cx, handle).is_none(),
        "取消之后不该冒出一句回执"
    );
}

// 选了一个读不了的文件：要把失败原因说出来，而不是静默什么都不发生
#[gpui::test]
fn importing_a_missing_file_reports_the_reason(cx: &mut TestAppContext) {
    let (handle, mut cx) = open_app(cx);
    let before = shelf_book_count(&cx, handle);

    let import = center_of(&mut cx, "shelf-import");
    cx.simulate_click(import, Modifiers::none());
    cx.run_until_parked();

    let missing = std::env::temp_dir().join("txt-rs-test-根本不存在.txt");
    let _ = std::fs::remove_file(&missing);
    cx.cx.simulate_path_prompt_response(|_| Some(vec![missing]));
    cx.run_until_parked();

    assert_eq!(shelf_book_count(&cx, handle), before, "失败不该改动书库");
    let notice = shelf_notice(&cx, handle).expect("失败要有一句回执");
    assert!(notice.contains("读不了"), "{notice}");
}
// 落盘的目录：每个测试一个，跑完删掉
struct TempHome(std::path::PathBuf);

impl TempHome {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("txt-rs-home-{name}"));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }

    fn path(&self) -> std::path::PathBuf {
        self.0.clone()
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open_disk_app(
    cx: &mut TestAppContext,
    home: std::path::PathBuf,
) -> (WindowHandle<Root>, VisualTestContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(|cx| {
        cx.text_system()
            .add_fonts(crate::assets::fonts())
            .expect("failed to load bundled fonts");
    });

    let handle = cx.open_window(size(px(1280.), px(720.)), move |window, cx| {
        Root::boot(window, cx, app::Boot::Disk(home.clone()))
    });
    let visual = VisualTestContext::from_window(handle.into(), cx);
    visual.run_until_parked();
    (handle, visual)
}

// 重启之后书与进度都还在：这是落盘最核心的一条
#[gpui::test]
fn the_shelf_and_the_progress_survive_a_restart(cx: &mut TestAppContext) {
    let home = TempHome::new("restart");

    // 第一次启动：书库是播种出来的四本，翻几页再退出
    let (handle, mut visual) = open_disk_app(cx, home.path());
    let books = visual.read(|app| handle.read(app).unwrap().library().entries().len());
    assert_eq!(books, 4, "第一次启动要播种四本样本");

    let first = visual.read(|app| handle.read(app).unwrap().library().entries()[0].id.clone());
    let center = center_of(&mut visual, "book-1");
    visual.simulate_click(center, Modifiers::none());
    visual.run_until_parked();
    for _ in 0..3 {
        visual.simulate_keystrokes("right");
        visual.run_until_parked();
    }
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();

    // 盘上确实写下了进度（不等第二次启动来证明）
    let percent = app::storage::load_session(&home.path())
        .progress(&first)
        .expect("翻过页就该有进度");
    assert!(percent > 0., "进度没写下去：{percent}");

    // 第二次启动：同一个 app 里再开一个窗口，就是"再启一次"
    let mut app_cx = visual.cx;
    let (handle2, cx2) = open_disk_app(&mut app_cx, home.path());
    let restored = cx2.read(|app| {
        let root = handle2.read(app).unwrap();
        (
            root.library().entries().len(),
            root.session().progress(&first),
        )
    });
    assert_eq!(restored.0, 4, "重开之后书要还在");
    assert_eq!(restored.1, Some(percent), "重开之后进度要还在");
}

// 删书要先问一句：点 × 只出确认条，点"取消"什么都没发生，点"删除"才真的少一本
#[gpui::test]
fn deleting_a_book_asks_before_it_goes(cx: &mut TestAppContext) {
    let (handle, mut visual) = open_app(cx);
    let before = shelf_book_count(&visual, handle);
    let history = history_len(&visual, handle);

    // 点账目行右端的 ×：卡片还在，确认条出现，没有跳进阅读页
    let ask = center_of(&mut visual, "book-1-del");
    visual.simulate_click(ask, Modifiers::none());
    visual.run_until_parked();
    assert!(visual.debug_bounds("book-1-ask").is_some(), "要出确认条");
    assert_eq!(shelf_book_count(&visual, handle), before, "确认前不能删");
    assert_eq!(history_len(&visual, handle), history, "点 × 不该打开这本书");

    // 取消：确认条收回，卡片恢复
    let cancel = center_of(&mut visual, "book-1-cancel");
    visual.simulate_click(cancel, Modifiers::none());
    visual.run_until_parked();
    assert!(visual.debug_bounds("book-1-ask").is_none());
    assert_eq!(shelf_book_count(&visual, handle), before, "取消不能删");

    // 再来一次并确认
    let ask = center_of(&mut visual, "book-1-del");
    visual.simulate_click(ask, Modifiers::none());
    visual.run_until_parked();
    let remove = center_of(&mut visual, "book-1-remove");
    visual.simulate_click(remove, Modifiers::none());
    visual.run_until_parked();

    assert_eq!(
        shelf_book_count(&visual, handle),
        before - 1,
        "确认之后少一本"
    );
    let notice = shelf_notice(&visual, handle).expect("删完要给一句回执");
    assert!(notice.contains("已删除"), "回执要说明删了哪本：{notice}");
    assert_eq!(
        history_len(&visual, handle),
        history,
        "删书之后还该停在书库"
    );
}

// 删掉的书不能带着进度留在 state.tsv 里，也不能在下次启动时复活
#[gpui::test]
fn deleting_a_book_also_drops_its_progress_on_disk(cx: &mut TestAppContext) {
    let home = TempHome::new("delete-disk");

    let (handle, mut visual) = open_disk_app(cx, home.path());
    let first = visual.read(|app| handle.read(app).unwrap().library().entries()[0].id.clone());

    // 先读一点，攒出一条进度
    let center = center_of(&mut visual, "book-1");
    visual.simulate_click(center, Modifiers::none());
    visual.run_until_parked();
    for _ in 0..3 {
        visual.simulate_keystrokes("right");
        visual.run_until_parked();
    }
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    assert!(
        app::storage::load_session(&home.path())
            .progress(&first)
            .is_some(),
        "删之前该先有进度"
    );

    // 回书库删掉它（中间热区弹出胶囊，再点"返回"，和真实操作一样）
    let center_zone = center_of(&mut visual, "zone-center");
    visual.simulate_click(center_zone, Modifiers::none());
    visual.run_until_parked();
    let back = center_of(&mut visual, "reader-back");
    visual.simulate_click(back, Modifiers::none());
    visual.run_until_parked();
    assert!(visual.debug_bounds("shelf-page").is_some(), "要回到书库");
    let ask = center_of(&mut visual, "book-1-del");
    visual.simulate_click(ask, Modifiers::none());
    visual.run_until_parked();
    let remove = center_of(&mut visual, "book-1-remove");
    visual.simulate_click(remove, Modifiers::none());
    visual.run_until_parked();

    let saved = app::storage::load_session(&home.path());
    assert!(saved.progress(&first).is_none(), "删书要把它的进度一起带走");

    // 再启一次：书不该复活
    let mut app_cx = visual.cx;
    let (handle2, cx2) = open_disk_app(&mut app_cx, home.path());
    let after = cx2.read(|app| handle2.read(app).unwrap().library().entries().len());
    assert_eq!(after, 3, "重开之后只剩三本");
}
