//! 界面状态的落盘：设置与进度都经 `txt_store`，客户端不碰 `std::fs`。

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use txt_store::{Progress, Settings, Storage};

    fn store() -> Result<Storage, String> {
        Storage::open().map_err(|error| format!("打开数据目录失败：{error}"))
    }

    pub fn load_settings() -> Settings {
        store().map(|store| store.load_settings()).unwrap_or_default()
    }

    pub fn save_settings(settings: &Settings) {
        // 偏好写不进去不该打断阅读，安静失败即可
        if let Ok(store) = store() {
            let _ = store.save_settings(settings);
        }
    }

    pub fn load_progress() -> Progress {
        store()
            .map(|store| store.load_progress())
            .unwrap_or_else(|_| Progress::empty())
    }

    pub fn save_progress(progress: &Progress) {
        if let Ok(store) = store() {
            let _ = store.save_progress(progress);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod native {
    use txt_store::{Progress, Settings};

    pub fn load_settings() -> Settings {
        Settings::default()
    }

    pub fn save_settings(_settings: &Settings) {}

    pub fn load_progress() -> Progress {
        Progress::empty()
    }

    pub fn save_progress(_progress: &Progress) {}
}

pub use native::{load_progress, load_settings, save_progress, save_settings};

/// 当前 Unix 秒。读不到系统时钟就返回 0，卡片上最多显示不出"多久以前"，不影响别的。
pub fn now_secs() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}
