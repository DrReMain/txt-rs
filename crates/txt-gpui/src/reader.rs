use std::path::PathBuf;

use crate::domain::{Document, Progress, ReaderConfig};
use gpui::{AnyElement, Context, Render, Window, div, prelude::*, px, rems};

use crate::ui::ThemeState;

use crate::paths;

const SAMPLE: &str = "\
书名：示例文本
作者：txt-rs

第一章 起点

风从窗缝里挤进来，带着一点凉。桌上的茶已经冷了，他却没有起身。

这是一段用来观察排版的正文。字号、行高、段间距都可以在运行时调，
按 cmd-= 放大，cmd-- 缩小，观察行宽与换行的变化。

中文没有空格，换行由断行规则决定；这正是阅读器最难的部分之一。
骨架阶段先让它「能滚动、能换章」。

第二章 转折

他把书翻到第七页，发现那一页是空白的。

空白有时候比文字更有内容。

第三章 结束

天亮了。

（示例文本到此结束。下一步：把 SAMPLE 换成真实文件读取。）
";

pub struct ReaderView {
    document: Document,
    chapter: usize,
    config: ReaderConfig,
    config_path: Option<PathBuf>,
}

impl ReaderView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        let config_path = paths::config_file();
        let config = config_path
            .as_deref()
            .map(ReaderConfig::load)
            .unwrap_or_default();
        let chapter = config
            .progress
            .as_ref()
            .map(|progress| progress.chapter)
            .unwrap_or(0);

        let document = Document::from_text(SAMPLE);
        let chapter = chapter.min(document.chapters().len().saturating_sub(1));

        Self {
            document,
            chapter,
            config,
            config_path,
        }
    }

    pub fn next_chapter(&mut self, cx: &mut Context<Self>) {
        let last = self.document.chapters().len().saturating_sub(1);
        if self.chapter < last {
            self.chapter += 1;
            self.persist();
            cx.notify();
        }
    }

    pub fn prev_chapter(&mut self, cx: &mut Context<Self>) {
        if self.chapter > 0 {
            self.chapter -= 1;
            self.persist();
            cx.notify();
        }
    }

    pub fn increase_font_size(&mut self, cx: &mut Context<Self>) {
        self.config.bump_font_size(2.0);
        self.persist();
        cx.notify();
    }

    pub fn decrease_font_size(&mut self, cx: &mut Context<Self>) {
        self.config.bump_font_size(-2.0);
        self.persist();
        cx.notify();
    }

    /// 配置很小（几百字节），同步写一下可以接受。
    /// 真要做大（书库索引、阅读时长）就得挪到后台任务，避免卡住 UI 线程。
    fn persist(&mut self) {
        self.config.progress = Some(Progress {
            chapter: self.chapter,
            offset: 0,
        });
        if let Some(path) = &self.config_path
            && let Err(err) = self.config.save(path)
        {
            log::warn!("保存配置失败：{err}");
        }
    }
}

impl Render for ReaderView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = ThemeState::current(cx);
        let chapter_count = self.document.chapters().len();
        let title = self
            .document
            .chapters()
            .get(self.chapter)
            .map(|chapter| chapter.title.clone())
            .unwrap_or_else(|| "（空）".to_string());

        let body = self.document.chapter_text(self.chapter).unwrap_or_default();
        let paragraphs: Vec<AnyElement> = body
            .split('\n')
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                div()
                    .w_full()
                    .mb(px(12.))
                    .child(line.trim().to_string())
                    .into_any_element()
            })
            .collect();

        let text_style = div()
            .text_size(px(self.config.font_size))
            .line_height(rems(self.config.line_height))
            .text_color(theme.text);

        div()
            .size_full()
            .flex()
            .flex_col()
            // ---- 章节头 ----
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(56.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(div().text_sm().text_color(theme.text_muted).child(format!(
                        "{}/{} 章 · {} · {:.0}px",
                        self.chapter + 1,
                        chapter_count,
                        self.document.encoding().label(),
                        self.config.font_size,
                    ))),
            )
            // ---- 正文（可滚动）----
            .child(
                div()
                    .id("reader-body")
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_y_scroll()
                    .px(px(56.))
                    .py(px(28.))
                    .child(text_style.children(paragraphs)),
            )
            // ---- 底部提示 ----
            .child(
                div()
                    .px(px(56.))
                    .py(px(8.))
                    .text_xs()
                    .text_color(theme.text_muted)
                    .border_t_1()
                    .border_color(theme.border)
                    .child("space / pageup / pagedown 换章 · cmd-= / cmd-- 调字号 · cmd-t 换主题"),
            )
    }
}
