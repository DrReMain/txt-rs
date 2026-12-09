//! 应用目录。web 端没有文件系统，返回 `None` 由上层降级到内存态。

use std::path::PathBuf;

pub fn app_dir() -> Option<PathBuf> {
    #[cfg(target_family = "wasm")]
    {
        None
    }

    #[cfg(not(target_family = "wasm"))]
    {
        let base = if cfg!(target_os = "windows") {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join("Library/Application Support"))
        } else {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
        };
        base.map(|base| base.join("txt-rs"))
    }
}

pub fn config_file() -> Option<PathBuf> {
    app_dir().map(|dir| dir.join("config.json"))
}
