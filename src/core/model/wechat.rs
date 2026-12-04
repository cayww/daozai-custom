//! model 的 wechat 定义。
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WechatWakeMethod {
    #[default]
    Tray,
    Shortcut,
}
impl WechatWakeMethod {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::Shortcut => "shortcut",
        }
    }

    pub(super) fn parse(value: &str) -> Self {
        if value == "shortcut" { Self::Shortcut } else { Self::Tray }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WechatWakeShortcut {
    pub(crate) modifiers: u8,
    pub(crate) key: u16,
}
impl WechatWakeShortcut {
    pub(crate) const ALT: u8 = 1;
    pub(crate) const CTRL: u8 = 2;
    pub(crate) const SHIFT: u8 = 4;

    pub(crate) fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split(['+', '＋']).map(str::trim);
        let key = parts.next_back()?.to_ascii_uppercase();
        let key = match key.as_bytes() {
            [key @ (b'A'..=b'Z' | b'0'..=b'9')] => u16::from(*key),
            // 上游 v0.6.73：微信唤起组合键支持空格。
            _ if matches!(key.as_str(), "SPACE" | "空格") => 0x20,
            _ => 0x6f + key.strip_prefix('F')?.parse::<u16>().ok().filter(|key| (1..=12).contains(key))?,
        };
        let mut modifiers = 0;
        for part in parts {
            let modifier = match part.to_ascii_lowercase().as_str() {
                "alt" => Self::ALT,
                "ctrl" | "control" => Self::CTRL,
                "shift" => Self::SHIFT,
                _ => return None,
            };
            if modifiers & modifier != 0 {
                return None;
            }
            modifiers |= modifier;
        }
        // Alt+F4 由 Windows 用来关闭当前窗口。
        (modifiers != 0 && !(modifiers & Self::ALT != 0 && key == 0x73))
            .then_some(Self { modifiers, key })
    }
}
