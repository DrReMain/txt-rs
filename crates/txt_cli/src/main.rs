use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};

use txt_core::decode::decode;
use txt_core::fallback::{DEFAULT_MIN_AVG_BYTES, looks_reasonable};
use txt_core::hash::content_hash;
use txt_core::index::BookIndex;
use txt_core::model::BookMeta;
use txt_core::pattern::SplitRules;
use txt_core::split::split;

const USAGE: &str = "\
txt-cli —— txt-rs 的调试与压测工具

用法：
  txt-cli gen <输出文件> [章数]
      生成一本假的 UTF-8 书，用于压测折章、排版与搜索。

  txt-cli decode <文件>
      只做 UTF-8 解码，报告字节数、字符数、行数与首行。

  txt-cli chapters <文件> [列出章数]
      折章并报告章数、平均章长、校验结果与头几章标题。

  txt-cli index <文件> [索引文件]
      折章并写出索引，再回读校验。默认索引文件名为 <文件>.idx。

  txt-cli help
      打印本说明。
";

const DEFAULT_CHAPTERS: usize = 100;
const DEFAULT_LISTED_CHAPTERS: usize = 10;
const PREVIEW_CHARS: usize = 40;

enum Command {
    Gen {
        output: PathBuf,
        chapters: usize,
    },
    Decode {
        input: PathBuf,
    },
    Chapters {
        input: PathBuf,
        listed: usize,
    },
    Index {
        input: PathBuf,
        output: Option<PathBuf>,
    },
    Help,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match parse_args(&args) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("{message}");
            println!();
            print!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("出错：{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    let Some(name) = args.first() else {
        return Err("缺少子命令".to_string());
    };

    match name.as_str() {
        "help" | "--help" | "-h" => Ok(Command::Help),
        "gen" => {
            let output = args
                .get(1)
                .map(PathBuf::from)
                .ok_or("gen 需要输出文件路径")?;
            let chapters = match args.get(2) {
                Some(text) => text
                    .parse::<usize>()
                    .map_err(|_| format!("章数不是整数：{text}"))?,
                None => DEFAULT_CHAPTERS,
            };
            if chapters == 0 {
                return Err("章数至少为 1".to_string());
            }
            Ok(Command::Gen { output, chapters })
        }
        "decode" => {
            let input = args
                .get(1)
                .map(PathBuf::from)
                .ok_or("decode 需要输入文件路径")?;
            Ok(Command::Decode { input })
        }
        "chapters" => {
            let input = args
                .get(1)
                .map(PathBuf::from)
                .ok_or("chapters 需要输入文件路径")?;
            let listed = match args.get(2) {
                Some(text) => text
                    .parse::<usize>()
                    .map_err(|_| format!("列出章数不是整数：{text}"))?,
                None => DEFAULT_LISTED_CHAPTERS,
            };
            Ok(Command::Chapters { input, listed })
        }
        "index" => {
            let input = args
                .get(1)
                .map(PathBuf::from)
                .ok_or("index 需要输入文件路径")?;
            let output = args.get(2).map(PathBuf::from);
            Ok(Command::Index { input, output })
        }
        other => Err(format!("未知子命令：{other}")),
    }
}

fn run(command: Command) -> Result<()> {
    match command {
        Command::Help => {
            print!("{USAGE}");
            Ok(())
        }
        Command::Gen { output, chapters } => gen_book(&output, chapters),
        Command::Decode { input } => decode_report(&input),
        Command::Chapters { input, listed } => chapters_report(&input, listed),
        Command::Index { input, output } => index_report(&input, output.as_deref()),
    }
}

fn gen_book(path: &Path, chapters: usize) -> Result<()> {
    let file = File::create(path).with_context(|| format!("建文件失败 {}", path.display()))?;
    let mut writer = BufWriter::new(file);

    for number in 1..=chapters {
        writeln!(writer, "第{number}章 测试标题{number}").context("写文件失败")?;

        for paragraph in 1..=6 {
            writeln!(
                writer,
                "这是第{number}章的第{paragraph}段正文，用来压测按章切分和排版。"
            )
            .context("写文件失败")?;
        }

        writeln!(writer).context("写文件失败")?;
    }

    writer.flush().context("落盘失败")?;
    println!("已生成 {} 章到 {}", chapters, path.display());

    Ok(())
}

fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).with_context(|| format!("读文件失败 {}", path.display()))
}

fn decode_report(path: &Path) -> Result<()> {
    let bytes = read_bytes(path)?;
    let text = decode(&bytes).with_context(|| format!("{} 不是可用的 UTF-8", path.display()))?;

    let first_line = text.lines().next().unwrap_or("");

    println!("文件 {}", path.display());
    println!(
        "字节 {} 字符 {} 行 {}",
        bytes.len(),
        text.chars().count(),
        text.lines().count()
    );
    println!("首行 {}", preview(first_line, PREVIEW_CHARS));

    Ok(())
}

fn chapters_report(path: &Path, listed: usize) -> Result<()> {
    let bytes = read_bytes(path)?;
    let text = decode(&bytes).with_context(|| format!("{} 不是可用的 UTF-8", path.display()))?;
    let book = split(text, &SplitRules::default());

    print!(
        "文件 {}\n{}",
        path.display(),
        chapters_summary(&book, listed)
    );

    Ok(())
}

fn chapters_summary(book: &BookMeta, listed: usize) -> String {
    let count = book.chapters.len();
    let average = book.source_bytes as usize / count.max(1);

    let mut out = String::new();
    out.push_str(&format!("章数 {count} 平均章长 {average} 字节\n"));

    match book.validate() {
        Ok(()) => out.push_str("校验 ok\n"),
        Err(error) => out.push_str(&format!("校验失败 {error}\n")),
    }

    out.push_str(&format!(
        "切法合理 {}（门槛：平均章长 >= {} 字节）\n",
        looks_reasonable(&book.chapters, book.source_bytes, DEFAULT_MIN_AVG_BYTES),
        DEFAULT_MIN_AVG_BYTES
    ));

    for (index, chapter) in book.chapters.iter().take(listed).enumerate() {
        out.push_str(&format!(
            "{:>4} [{:>8}..{:<8}] {}\n",
            index + 1,
            chapter.start,
            chapter.end(),
            preview(&chapter.title, PREVIEW_CHARS)
        ));
    }

    if listed != 0 && listed < count {
        let last = &book.chapters[count - 1];
        out.push_str(&format!(
            "  …… 共 {count} 章，末章：\n{:>4} [{:>8}..{:<8}] {}\n",
            count,
            last.start,
            last.end(),
            preview(&last.title, PREVIEW_CHARS)
        ));
    }

    out
}

fn index_report(path: &Path, output: Option<&Path>) -> Result<()> {
    let bytes = read_bytes(path)?;
    let text = decode(&bytes).with_context(|| format!("{} 不是可用的 UTF-8", path.display()))?;
    let book = split(text, &SplitRules::default());
    let hash = content_hash(text.as_bytes());

    let source_bytes = book.source_bytes;
    let index = BookIndex::new(hash, source_bytes, book.chapters);
    let encoded = index.to_bytes().context("编码索引失败")?;

    let target = match output {
        Some(path) => path.to_path_buf(),
        None => default_index_path(path),
    };
    fs::write(&target, &encoded).with_context(|| format!("写索引失败 {}", target.display()))?;

    let stored = read_bytes(&target)?;
    let read_back = BookIndex::from_bytes(&stored)
        .with_context(|| format!("回读索引失败 {}", target.display()))?;

    println!("文件 {}", path.display());
    println!("索引 {}", target.display());
    println!("内容哈希 {hash:016x}");
    println!("章数 {} 索引字节 {}", index.chapters.len(), encoded.len());
    println!("回读命中 {}", read_back.is_current(hash));
    println!("回读相等 {}", read_back == index);

    Ok(())
}

fn default_index_path(input: &Path) -> PathBuf {
    let mut name = input.as_os_str().to_owned();
    name.push(".idx");
    PathBuf::from(name)
}

fn preview(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (index, ch) in text.chars().enumerate() {
        if index == max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use txt_core::model::ChapterMeta;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn book_of(chapters: &[(u32, u32, &str)]) -> BookMeta {
        let mut book = BookMeta::default();
        for (start, len, title) in chapters {
            book.chapters.push(ChapterMeta::new(*start, *len, *title));
        }
        book.source_bytes = book
            .chapters
            .last()
            .map(|chapter| chapter.end())
            .unwrap_or(0);
        book
    }

    #[test]
    fn help_is_accepted() {
        assert!(matches!(parse_args(&args(&["help"])), Ok(Command::Help)));
        assert!(matches!(parse_args(&args(&["--help"])), Ok(Command::Help)));
    }

    #[test]
    fn gen_defaults_to_one_hundred_chapters() {
        match parse_args(&args(&["gen", "out.txt"])) {
            Ok(Command::Gen { output, chapters }) => {
                assert_eq!(output, PathBuf::from("out.txt"));
                assert_eq!(chapters, 100);
            }
            _ => panic!("应解析成 gen"),
        }
    }

    #[test]
    fn gen_rejects_bad_chapter_counts() {
        assert!(parse_args(&args(&["gen", "out.txt", "0"])).is_err());
        assert!(parse_args(&args(&["gen", "out.txt", "abc"])).is_err());
    }

    #[test]
    fn gen_requires_an_output_path() {
        assert!(parse_args(&args(&["gen"])).is_err());
    }

    #[test]
    fn unknown_command_is_an_error() {
        assert!(parse_args(&args(&["nope"])).is_err());
        assert!(parse_args(&args(&[])).is_err());
    }

    #[test]
    fn decode_requires_an_input_path() {
        assert!(parse_args(&args(&["decode"])).is_err());

        match parse_args(&args(&["decode", "book.txt"])) {
            Ok(Command::Decode { input }) => assert_eq!(input, PathBuf::from("book.txt")),
            _ => panic!("应解析成 decode"),
        }
    }

    #[test]
    fn chapters_defaults_to_ten_listed() {
        match parse_args(&args(&["chapters", "book.txt"])) {
            Ok(Command::Chapters { input, listed }) => {
                assert_eq!(input, PathBuf::from("book.txt"));
                assert_eq!(listed, 10);
            }
            _ => panic!("应解析成 chapters"),
        }
    }

    #[test]
    fn chapters_reads_listed_count_and_rejects_bad_ones() {
        assert!(parse_args(&args(&["chapters"])).is_err());
        assert!(parse_args(&args(&["chapters", "book.txt", "abc"])).is_err());

        match parse_args(&args(&["chapters", "book.txt", "0"])) {
            Ok(Command::Chapters { listed, .. }) => assert_eq!(listed, 0),
            _ => panic!("列出章数为 0 应被接受"),
        }
    }

    #[test]
    fn chapters_summary_reports_counts_and_validation() {
        let book = book_of(&[
            (0, 10, "第一章 开端"),
            (10, 20, "第二章 发展"),
            (30, 30, "第三章 结局"),
        ]);

        let summary = chapters_summary(&book, 10);

        assert!(summary.contains("章数 3 平均章长 20 字节"));
        assert!(summary.contains("校验 ok"));
        assert!(summary.contains("切法合理 false"));
        assert!(summary.contains("第三章 结局"));
        assert_eq!(summary.lines().count(), 6);
    }

    #[test]
    fn chapters_summary_handles_an_empty_book() {
        let summary = chapters_summary(&BookMeta::default(), 10);

        assert!(summary.contains("章数 0 平均章长 0 字节"));
        assert!(summary.contains("校验 ok"));
        assert!(summary.contains("切法合理 true"));
        assert_eq!(summary.lines().count(), 3);
    }

    #[test]
    fn chapters_summary_marks_truncation() {
        let book = book_of(&[
            (0, 10, "第一章 开端"),
            (10, 20, "第二章 发展"),
            (30, 30, "第三章 结局"),
        ]);

        let summary = chapters_summary(&book, 2);

        assert!(summary.contains("共 3 章"));
        assert!(summary.contains("第三章 结局"));
        assert_eq!(summary.lines().count(), 7);

        let summary = chapters_summary(&book, 0);
        assert!(!summary.contains("共 3 章"));
        assert_eq!(summary.lines().count(), 3);
    }

    #[test]
    fn index_requires_an_input_path() {
        assert!(parse_args(&args(&["index"])).is_err());

        match parse_args(&args(&["index", "book.txt"])) {
            Ok(Command::Index { input, output }) => {
                assert_eq!(input, PathBuf::from("book.txt"));
                assert!(output.is_none());
            }
            _ => panic!("应解析成 index"),
        }
    }

    #[test]
    fn index_accepts_an_explicit_output() {
        match parse_args(&args(&["index", "book.txt", "custom.idx"])) {
            Ok(Command::Index { output, .. }) => {
                assert_eq!(output, Some(PathBuf::from("custom.idx")));
            }
            _ => panic!("应解析成 index"),
        }
    }

    #[test]
    fn default_index_path_appends_the_suffix() {
        assert_eq!(
            default_index_path(Path::new("a/b.txt")),
            PathBuf::from("a/b.txt.idx")
        );
        assert_eq!(
            default_index_path(Path::new("book")),
            PathBuf::from("book.idx")
        );
    }

    #[test]
    fn preview_marks_truncation() {
        assert_eq!(preview("第一章 开端", 40), "第一章 开端");
        assert_eq!(preview("一二三四五", 3), "一二三…");
        assert_eq!(preview("", 5), "");
    }
}
