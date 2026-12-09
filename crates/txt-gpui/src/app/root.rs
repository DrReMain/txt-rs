use std::time::Duration;

use gpui::{
    App, Context, DismissEvent, KeyDownEvent, PathPromptOptions, Subscription, Window, div,
    prelude::*, px,
};
use txt_core::{BookId, Cross, LibraryStore, mock::MockLibrary};

use crate::assets::FONT_FAMILY;
use crate::chrome;
use crate::feature::directory::{DirectoryEvent, DirectoryView};
use crate::feature::font_size_picker::{FontSizeEvent, FontSizePicker};
use crate::feature::paper_picker::{PaperEvent, PaperPicker};
use crate::feature::reader_bar::{ReaderBar, ReaderBarEvent};
use crate::feature::reading::{OpenAt, ReadingEvent, ReadingView};
use crate::feature::shelf::{Notice, ShelfEvent, ShelfView};
use crate::theme::{self, paper::PaperKind};
use crate::ui::overlay::{OverlayView, Slot};
use gpui::Focusable;

use super::import::{self, ImportError, Imported};

use super::keys::{self, Turn};
use super::router::{Route, Router};
use super::session::Session;
use super::source::Library;

// 四个浮层的槽位。放在一起，画的时候按同一套层序，关的时候走同一套流程
#[derive(Default)]
pub struct Overlays {
    pub directory: Slot<DirectoryView>,
    pub paper: Slot<PaperPicker>,
    pub font: Slot<FontSizePicker>,
    pub bar: Slot<ReaderBar>,
}

impl Overlays {
    pub fn any_open(&self) -> bool {
        self.directory.is_open()
            || self.paper.is_open()
            || self.font.is_open()
            || self.bar.is_open()
    }

    pub fn focus_handles(&self, cx: &App) -> Vec<gpui::FocusHandle> {
        [
            self.directory.focus_handle(cx),
            self.paper.focus_handle(cx),
            self.font.focus_handle(cx),
            self.bar.focus_handle(cx),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

// 槽位的身份。退场定时器只认它，不认具体类型
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotId {
    Directory,
    Paper,
    Font,
    Bar,
}

// "改了状态"与"画过这一版"的计数。测试用它抓"改了状态却没走到渲染"
#[derive(Default, Debug)]
struct Revision {
    changed: u64,
    painted: u64,
}

pub struct Root {
    router: Router,
    library: Library,
    session: Session,
    shelf: gpui::Entity<ShelfView>,
    reading: gpui::Entity<ReadingView>,
    // 键盘翻页要有人接键：Root 自己是焦点持有者，子浮层拿焦点时事件仍会冒泡上来
    focus: gpui::FocusHandle,
    overlays: Overlays,
    revision: Revision,
    // 数据目录：桌面端才有；`None` 表示这套状态只活在内存里（测试与 web）
    home: Option<std::path::PathBuf>,
    // 上次落盘时的进度：只有真走过一页才写盘，别每帧都碰一次文件
    saved_percent: Option<f32>,
    _subscriptions: Vec<Subscription>,
}

// 一套状态从哪来。视图构造只认这一个入口，
// 于是"磁盘上的书库"与"内存假书库"在测试里可以随手互换
pub enum Boot {
    // 假数据，不碰文件系统
    Memory,
    // 真书库：索引 + 正文 + 偏好进度都落在 `home` 下
    #[cfg(not(target_family = "wasm"))]
    Disk(std::path::PathBuf),
}

impl Root {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::boot(window, cx, Boot::Memory)
    }

    pub fn boot(window: &mut Window, cx: &mut Context<Self>, boot: Boot) -> Self {
        let (store, session, home): (Box<dyn LibraryStore>, Session, Option<_>) = match boot {
            Boot::Memory => (Box::new(MockLibrary::new()), Session::new(), None),
            #[cfg(not(target_family = "wasm"))]
            Boot::Disk(root) => match super::storage::open_store(&root) {
                Ok(store) => (store, super::storage::load_session(&root), Some(root)),
                // 读不了盘就退回内存书库：能看能读，只是不留痕
                Err(err) => {
                    eprintln!("[storage] 打不开书库 {root:?}：{err}");
                    (Box::new(MockLibrary::new()), Session::new(), None)
                }
            },
        };
        let library = Library::new(store);
        let revision = Revision::default();

        let shelf = cx.new(|cx| ShelfView::new(library.shelf_books(&session), cx));
        let reading = cx.new(ReadingView::new);
        // 窗口缩放不触发 render，只能靠 bounds 观察者把排版作废
        reading.update(cx, |view, cx| view.watch_resize(window, cx));

        // 订阅要持有，否则 new 结束就静默失效
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &shelf,
            window,
            |this, _view, event: &ShelfEvent, window, cx| match event {
                ShelfEvent::Open(book) => {
                    // 进书就说明回执已经看过：别让它留在顶栏里过期
                    this.shelf.update(cx, |view, cx| view.clear_notice(cx));
                    this.navigate(
                        Route::Reading {
                            book: book.clone(),
                            chapter: 1,
                        },
                        cx,
                    );
                    // 进阅读页把焦点收到 Root：方向键、A/D 才能收到。
                    // 子浮层自己拿焦点时，事件仍会冒泡到 Root
                    window.focus(&this.focus, cx);
                }
                // 导入：界面向数据层要一本新书，平台差异（选文件）收在这一处
                ShelfEvent::Import => this.begin_import(window, cx),
                // 删书：数据层先删，再把库、进度、回执、盘各刷一遍
                ShelfEvent::Remove(book) => this.remove_book(book, cx),
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &reading,
            window,
            |this, _view, event: &ReadingEvent, window, cx| match event {
                ReadingEvent::CenterZone => this.toggle_reader_bar(window, cx),
                ReadingEvent::LeftZone => this.turn_page(Turn::Backward, window, cx),
                ReadingEvent::RightZone => this.turn_page(Turn::Forward, window, cx),
            },
        ));

        Self {
            router: Router::new(),
            library,
            session,
            shelf,
            reading,
            focus: cx.focus_handle(),
            overlays: Overlays::default(),
            revision,
            home,
            saved_percent: None,
            _subscriptions: subscriptions,
        }
    }

    // 测试用的"跳过去、不留历史"入口：只换掉当前这一项
    #[cfg(test)]
    pub fn replace(&mut self, route: Route, cx: &mut Context<Self>) {
        self.replace_at(route, OpenAt::Top, cx);
    }

    pub fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if !self.router.push(route.clone()) {
            return;
        }
        // 换页时浮层不该跟着漂过去
        self.dismiss_all_now(cx);
        self.revision.changed += 1;
        cx.notify();
        self.enter(route, OpenAt::Top, cx);
    }

    // 就地替换栈顶。跳章不是"又开了一页"，返回仍应回到书库而不是上一章
    fn replace_at(&mut self, route: Route, at: OpenAt, cx: &mut Context<Self>) {
        if *self.router.current() == route && at == OpenAt::Top {
            return;
        }
        if self.router.replace(route.clone()) {
            self.revision.changed += 1;
            cx.notify();
        }
        self.enter(route, at, cx);
    }

    // 把路由参数喂给子 view。反过来的顺序会有一帧"路由已是阅读页、子 view 还没有书"
    fn enter(&mut self, route: Route, at: OpenAt, cx: &mut Context<Self>) {
        match route {
            Route::Shelf => self.refresh_shelf(cx),
            Route::Reading { book, chapter } => {
                let Some(opening) = self.library.opening(&book, chapter, at) else {
                    eprintln!("[root] 取不到第 {chapter} 章");
                    return;
                };
                let paper = self.session.paper();
                let font_size = self.session.font_size();
                self.reading.update(cx, |view, cx| {
                    view.open(opening, cx);
                    view.set_paper(paper, cx);
                    view.set_font_size(font_size, cx);
                });
            }
        }
    }

    // 书库的进度会被阅读过程改变：回到书库时只换数据，不动滚动位置
    fn refresh_shelf(&mut self, cx: &mut Context<Self>) {
        let books = self.library.shelf_books(&self.session);
        self.shelf.update(cx, |view, cx| view.set_books(books, cx));
    }

    // 把偏好与进度写回数据目录。内存模式下这是个空操作。
    // 失败只记一行日志：读不了写不了也不该打断阅读
    fn persist(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(root) = &self.home
            && let Err(err) = super::storage::save_session(root, &self.session)
        {
            eprintln!("[storage] 写不了阅读状态：{err}");
        }
        #[cfg(target_family = "wasm")]
        let _ = &self.home;
    }

    // 导入入口：先弹平台的文件选择器，选完在后台读盘解码，最后回主线程收书。
    // 平台差异（桌面弹框 / web 不支持）只有这一处，视图只管发一个 `Import` 意图
    fn begin_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("选择 txt".into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            // 用户按取消也是 `Ok(Ok(None))`，不是错误
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            // 读盘、探测编码、切章都甩到后台：一本几 MB 的 txt 在主线程解会明显掉帧
            let (loaded, failed) = cx
                .background_executor()
                .spawn(async move { import::read_many(paths) })
                .await;
            this.update(cx, |root, cx| root.finish_import(loaded, failed, cx))
                .ok();
        })
        .detach();
    }

    // 收书：能收的进书库，收不了的合成一句话回执。一次导入只刷新一次书库
    fn finish_import(
        &mut self,
        loaded: Vec<Imported>,
        failed: Vec<ImportError>,
        cx: &mut Context<Self>,
    ) {
        let mut added = 0usize;
        let mut encodings: Vec<&'static str> = Vec::new();
        for imported in loaded {
            if self.library.import(imported.book).is_some() {
                added += 1;
                let label = imported.encoding.label();
                if !encodings.contains(&label) {
                    encodings.push(label);
                }
            }
        }
        if added > 0 {
            self.refresh_shelf(cx);
            // 书库的索引已经由 `insert` 写盘，这里只在有变化时顺手刷一遍状态
            self.persist();
        }

        let notice = match (added, failed.first()) {
            // 一个都没收进，把第一条错误原样交出去：用户要知道是哪个文件、为什么
            (0, Some(error)) if error.is_unsupported() => {
                Notice::error("web 端还没有接文件选择器，先在桌面端导入")
            }
            (0, Some(error)) => Notice::error(error.to_string()),
            // 全都收进来了：顺带告诉他是什么编码，省得以后怀疑乱码是自己看错了
            (n, None) if encodings.len() == 1 => {
                Notice::info(format!("已导入 {n} 本（{}）", encodings[0]))
            }
            (n, None) => Notice::info(format!("已导入 {n} 本")),
            // 有成的也有没成的：先说成了几本，再说失败几个
            (n, Some(error)) => {
                Notice::info(format!("导入 {n} 本，{} 个失败：{error}", failed.len()))
            }
        };

        self.shelf
            .update(cx, |view, cx| view.set_notice(notice, cx));
        self.revision.changed += 1;
        cx.notify();
    }

    // 删一本书。删是不可撤销的，所以确认这一步在书库里做完才走到这里；
    // 到了这里就只剩"把四份状态一起对齐"：库、会话、界面、盘
    fn remove_book(&mut self, book: &BookId, cx: &mut Context<Self>) {
        let Some(entry) = self.library.remove(book) else {
            return;
        };
        self.session.forget(book);
        self.refresh_shelf(cx);
        self.persist();

        self.shelf.update(cx, |view, cx| {
            view.set_notice(Notice::info(format!("已删除《{}》", entry.title)), cx)
        });
        self.revision.changed += 1;
        cx.notify();
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        let Some(route) = self.router.back() else {
            return;
        };
        self.dismiss_all_now(cx);
        // 离开阅读页是个天然的落盘点：进度与偏好一起写下去
        self.persist();
        self.revision.changed += 1;
        cx.notify();
        self.enter(route, OpenAt::Top, cx);
    }

    // 翻页的唯一入口：章内翻页交给阅读页，翻出章外由这里换章
    fn turn_page(&mut self, turn: Turn, window: &mut Window, cx: &mut Context<Self>) {
        let forward = matches!(turn, Turn::Forward);
        let cross = self
            .reading
            .update(cx, |view, cx| view.turn_page(forward, window, cx));

        let Some((book, chapter)) = self.router.place() else {
            return;
        };
        let total = self.library.chapter_total(&book);

        match cross {
            // 往后翻到章末：进下一章的第一屏
            Cross::NextChapter if chapter < total => {
                self.replace_at(
                    Route::Reading {
                        book,
                        chapter: chapter + 1,
                    },
                    OpenAt::Top,
                    cx,
                );
            }
            // 往前翻到章首：进上一章的最后一屏，否则会先看到上一章开头
            Cross::PrevChapter if chapter > 1 => {
                self.replace_at(
                    Route::Reading {
                        book,
                        chapter: chapter - 1,
                    },
                    OpenAt::Bottom,
                    cx,
                );
            }
            _ => {}
        }

        // 翻页/换章都改变了"读到哪了"：记进会话，顺手把胶囊推一次
        self.bookmark_and_sync(cx);
    }

    // gpui 没有数据绑定：进度只能靠这条"阅读页 → 会话 / 胶囊"的显式推手
    fn bookmark_and_sync(&mut self, cx: &mut Context<Self>) {
        let (title, percent) = self.reading.read(cx).progress();
        if let Some((book, _)) = self.router.place() {
            self.session.remember(&book, percent);
        }

        // 进度只在"真走过一段"时写盘：翻一页就写等于每次都碰文件，
        // 而按百分比判断又足够粗——差 0.5% 以内用户看不出区别
        let moved = match self.saved_percent {
            Some(saved) => (saved - percent).abs() > 0.005,
            None => true,
        };
        if moved {
            self.saved_percent = Some(percent);
            self.persist();
        }

        if let Some(bar) = self.overlays.bar.entity_cloned() {
            bar.update(cx, |bar, cx| bar.set_progress(title, percent, cx));
        }
    }

    // 焦点是不是还落在"自己人"身上：Root 本身，或者某个还活着的浮层。
    // 只看句柄不看去向——浮层刚打开时这一帧的绘制树里还没有它的节点，
    // 按绘制树判断会把焦点从浮层手里抢回来（Esc 就没人接了）
    fn focus_is_home(&self, window: &Window, cx: &App) -> bool {
        let Some(focused) = window.focused(cx) else {
            return false;
        };
        if focused == self.focus {
            return true;
        }
        self.overlays
            .focus_handles(cx)
            .into_iter()
            .any(|handle| handle == focused)
    }
}

// 浮层的开关与退场。四个浮层共用一套流程，差别只有槽位与各自的 CLOSE_MS
impl Root {
    fn dismiss_all_now(&mut self, cx: &mut Context<Self>) {
        if self.overlays.any_open() {
            self.clear_slot(SlotId::Directory);
            self.clear_slot(SlotId::Paper);
            self.clear_slot(SlotId::Font);
            self.clear_slot(SlotId::Bar);
            cx.notify();
        }
    }

    fn clear_slot(&mut self, id: SlotId) {
        match id {
            SlotId::Directory => self.overlays.directory.clear(),
            SlotId::Paper => self.overlays.paper.clear(),
            SlotId::Font => self.overlays.font.clear(),
            SlotId::Bar => self.overlays.bar.clear(),
        }
    }

    // 播退场动画，时长到了再真正移除。
    // 用户系统里关了动效就立即移除，否则会留一层看不见的整屏层继续吃点击
    fn close_slot(&mut self, id: SlotId, cx: &mut Context<Self>) {
        if cx.reduce_motion() {
            self.clear_slot(id);
            cx.notify();
            return;
        }

        let began = match id {
            SlotId::Directory => self.overlays.directory.begin_close(cx),
            SlotId::Paper => self.overlays.paper.begin_close(cx),
            SlotId::Font => self.overlays.font.begin_close(cx),
            SlotId::Bar => self.overlays.bar.begin_close(cx),
        };
        if !began {
            return;
        }

        let ms = match id {
            SlotId::Directory => DirectoryView::CLOSE_MS,
            SlotId::Paper => PaperPicker::CLOSE_MS,
            SlotId::Font => FontSizePicker::CLOSE_MS,
            SlotId::Bar => ReaderBar::CLOSE_MS,
        };
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
            this.update(cx, |root, cx| root.finish_close(id, cx)).ok();
        })
        .detach();
    }

    fn finish_close(&mut self, id: SlotId, cx: &mut Context<Self>) {
        let removed = match id {
            SlotId::Directory => self.overlays.directory.finish_if_closing(cx),
            SlotId::Paper => self.overlays.paper.finish_if_closing(cx),
            SlotId::Font => self.overlays.font.finish_if_closing(cx),
            SlotId::Bar => self.overlays.bar.finish_if_closing(cx),
        };
        if removed {
            cx.notify();
        }
    }

    fn toggle_reader_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.bar.is_open() {
            self.close_slot(SlotId::Bar, cx);
        } else {
            self.open_reader_bar(window, cx);
        }
    }

    fn open_reader_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.bar.is_open() || !self.router.is_reading() {
            return;
        }

        // 下面那颗胶囊要的进度从阅读页取，Root 只做搬运
        let (title, percent) = self.reading.read(cx).progress();
        let view = cx.new(|cx| ReaderBar::new(title, percent, cx));
        let subs = vec![
            cx.subscribe_in(&view, window, |this, _view, _: &DismissEvent, _w, cx| {
                this.close_slot(SlotId::Bar, cx)
            }),
            cx.subscribe_in(
                &view,
                window,
                |this, _view, event: &ReaderBarEvent, window, cx| match event {
                    ReaderBarEvent::Back => {
                        this.dismiss_all_now(cx);
                        this.back(cx);
                    }
                    ReaderBarEvent::Directory => this.open_directory(window, cx),
                    ReaderBarEvent::Paper => this.open_paper_picker(window, cx),
                    ReaderBarEvent::FontSize => this.open_font_picker(window, cx),
                    // 搜索还没有实现：入口先占着
                    ReaderBarEvent::Search => eprintln!("[reader-bar] 搜索（待实现）"),
                },
            ),
        ];

        self.overlays.bar.open(view.clone(), subs);
        // track_focus 只登记"能聚焦"，不主动给焦点；不给焦点，Esc 收不到
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn open_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((book, chapter)) = self.router.place() else {
            return;
        };
        if self.overlays.directory.is_open() {
            return;
        }

        // 目录内容从数据源要：书有几百章时，浮层不该自己编一份
        let toc = self.library.toc(&book);
        // 胶囊让位：选章节时不该再叠一个工具条
        self.close_slot(SlotId::Bar, cx);

        let view = cx.new(|cx| DirectoryView::new(chapter, toc, cx));
        let subs = vec![
            cx.subscribe_in(&view, window, |this, _view, _: &DismissEvent, _w, cx| {
                this.close_slot(SlotId::Directory, cx)
            }),
            cx.subscribe_in(
                &view,
                window,
                |this, _view, event: &DirectoryEvent, _w, cx| {
                    let DirectoryEvent::Jump(chapter) = event;
                    this.jump_to(*chapter, cx);
                },
            ),
        ];

        self.overlays.directory.open(view.clone(), subs);
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn jump_to(&mut self, chapter: u32, cx: &mut Context<Self>) {
        let Some((book, _)) = self.router.place() else {
            return;
        };
        self.close_slot(SlotId::Directory, cx);
        self.replace_at(Route::Reading { book, chapter }, OpenAt::Top, cx);
    }

    fn open_paper_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.paper.is_open() || !self.router.is_reading() {
            return;
        }
        // 胶囊让位：选纸时不该同时压着工具条
        self.close_slot(SlotId::Bar, cx);

        let view = cx.new(|cx| PaperPicker::new(self.session.paper(), cx));
        let subs = vec![
            cx.subscribe_in(&view, window, |this, _view, _: &DismissEvent, _w, cx| {
                this.close_slot(SlotId::Paper, cx)
            }),
            cx.subscribe_in(&view, window, |this, _view, event: &PaperEvent, _w, cx| {
                let PaperEvent::Pick(kind) = event;
                this.pick_paper(*kind, cx);
            }),
        ];

        self.overlays.paper.open(view.clone(), subs);
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    // 换纸：会话记一份给下次进阅读页用，阅读页自己立刻重绘
    fn pick_paper(&mut self, kind: PaperKind, cx: &mut Context<Self>) {
        if self.session.set_paper(kind) {
            self.persist();
            self.revision.changed += 1;
            cx.notify();
            self.reading.update(cx, |view, cx| view.set_paper(kind, cx));
        }
        self.close_slot(SlotId::Paper, cx);
    }

    fn open_font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.font.is_open() || !self.router.is_reading() {
            return;
        }
        // 胶囊让位：拖滑杆时不该还压着工具条
        self.close_slot(SlotId::Bar, cx);

        let view = cx.new(|cx| FontSizePicker::new(self.session.font_size(), cx));
        let subs = vec![
            cx.subscribe_in(&view, window, |this, _view, _: &DismissEvent, _w, cx| {
                this.close_slot(SlotId::Font, cx)
            }),
            cx.subscribe_in(
                &view,
                window,
                |this, _view, event: &FontSizeEvent, _w, cx| {
                    let FontSizeEvent::Set(size) = event;
                    this.apply_font_size(*size, cx);
                },
            ),
        ];

        self.overlays.font.open(view.clone(), subs);
        view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    // 拖滑杆时面板不关：字号是边拖边看的，关掉就没法调了
    fn apply_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        if !self.session.set_font_size(size) {
            return;
        }
        self.persist();
        self.revision.changed += 1;
        cx.notify();
        self.reading
            .update(cx, |view, cx| view.set_font_size(size, cx));
        // 字号变了行表就变了，行号会移动 → 进度也可能微调，胶囊要跟着走
        self.bookmark_and_sync(cx);
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 这一帧画的是哪一版。测试比对它和 changed，能发现"改了状态却没走到这里"
        self.revision.painted = self.revision.changed;

        // gpui 没有"焦点栈"：浮层被移除后，窗口的焦点仍然指着那个已经不存在的元素，
        // 键盘事件就落到窗口根节点上，表现成"关掉浮层之后翻页快捷键有时不灵"。
        // 所以每帧校一次：焦点既不在 Root 也不在任何还开着的浮层上，就收回 Root
        if !self.focus_is_home(window, cx) {
            window.focus(&self.focus, cx);
        }

        let theme = theme::shell();

        // 两种 view 类型不同，先擦成 AnyElement 再分支
        let body = match self.router.current() {
            Route::Shelf => self.shelf.clone().into_any_element(),
            Route::Reading { .. } => self.reading.clone().into_any_element(),
        };

        let mut content = div()
            // 浮层都靠 absolute + size_full 挂在 content 上：content 的高度必须是"确定值"，
            // 否则在真实窗口里浮层会被算成 0 尺寸、整层不绘制（测试环境仍能报出 bounds，很难发现）。
            // flex_1 只给了"能长"，min_h(0) 才让它的高度成为定值
            .relative()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .flex()
            .flex_col()
            // 底色只给内容区：根节点一铺，Mica / vibrancy 就被整片盖住
            .bg(theme.bg)
            .text_color(theme.text)
            .child(body);

        // 层序按绘制顺序：抽屉在最下，纸样与字号居中，胶囊在最上
        if let Some(directory) = self.overlays.directory.entity() {
            content = content.child(directory.clone());
        }
        if let Some(picker) = self.overlays.paper.entity() {
            content = content.child(picker.clone());
        }
        if let Some(picker) = self.overlays.font.entity() {
            content = content.child(picker.clone());
        }
        if let Some(bar) = self.overlays.bar.entity() {
            content = content.child(bar.clone());
        }

        let focus = self.focus.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(FONT_FAMILY)
            // 键盘翻页：焦点在 Root 上时，左右方向键与 A/D 都能翻。
            // 浮层自己拿焦点时事件照样冒泡到这里，所以开胶囊也还能翻页
            .track_focus(&focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if !this.router.is_reading() {
                    return;
                }
                if let Some(turn) =
                    keys::turn_key(ev.keystroke.key.as_str(), &ev.keystroke.modifiers)
                {
                    this.turn_page(turn, window, cx);
                }
            }))
            // 标题栏在 Windows / macOS 上是自绘的，在 Web 上是 0 高度
            .child(chrome::titlebar(window))
            .child(content)
    }
}

// 测试与外部只经由这些只读访问进入内部状态，避免把字段摊给所有人
impl Root {
    pub fn focus_handle(&self) -> &gpui::FocusHandle {
        &self.focus
    }

    pub fn route(&self) -> &Route {
        self.router.current()
    }

    pub fn history_len(&self) -> usize {
        self.router.depth()
    }

    pub fn reading(&self) -> &gpui::Entity<ReadingView> {
        &self.reading
    }

    pub fn shelf(&self) -> &gpui::Entity<ShelfView> {
        &self.shelf
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn overlays(&self) -> &Overlays {
        &self.overlays
    }

    #[cfg(test)]
    pub fn rev(&self) -> u64 {
        self.revision.changed
    }

    #[cfg(test)]
    pub fn seen_rev(&self) -> u64 {
        self.revision.painted
    }
}
