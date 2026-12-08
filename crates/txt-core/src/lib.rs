pub mod book;
pub mod decode;
pub mod layout;
pub mod mock;
pub mod split;
pub mod store;

pub use book::{Book, BookError, BookId, Chapter, content_hash};
pub use decode::{Decoded, SourceEncoding, decode, normalize_breaks};
pub use layout::{
    ChapterMetrics, Cross, TypeStyle, Viewport, Window, last_screen, percent, rows_per_page, turn,
    window_at,
};
pub use store::{BookEntry, LibraryStore, TocEntry};
