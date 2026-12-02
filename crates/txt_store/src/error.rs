/// 存储层错误。
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("拿不到数据目录：{0}")]
    NoDataDir(&'static str),

    #[error("路径已存在但不是目录：{path}")]
    NotADirectory { path: String },

    #[error("无法创建目录 {path}：{source}")]
    CreateDir {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("目录不可写 {path}：{source}")]
    Unwritable {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("读写文件失败 {path}：{source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("书库清单版本 {version} 不支持（当前为 {current}）")]
    UnsupportedVersion { version: u32, current: u32 },

    #[error("这本书有 {bytes} 字节，超过上限 {limit} 字节")]
    TooLarge { bytes: u64, limit: u64 },

    #[error("这是 UTF-16 文件，暂只支持 UTF-8")]
    Utf16Unsupported,

    #[error("不是合法的 UTF-8，首个非法字节在第 {offset} 字节")]
    NotUtf8 { offset: usize },
}
