// 键盘映射集中在这里：界面各处只问"这个键要干什么"，不自己认键名
pub enum Turn {
    Forward,
    Backward,
}

// 阅读页的翻页键：左右方向键与 A/D。
// 带修饰键的组合不接管，留给系统（Cmd+Q 之类）
pub fn turn_key(key: &str, modifiers: &gpui::Modifiers) -> Option<Turn> {
    if modifiers.control || modifiers.alt || modifiers.platform {
        return None;
    }
    match key {
        "left" | "a" => Some(Turn::Backward),
        "right" | "d" => Some(Turn::Forward),
        _ => None,
    }
}
