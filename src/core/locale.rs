//! 岛仔的界面语言，在窗口和托盘线程间共享。

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Chinese,
    English,
}

impl Language {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Chinese => "zh-CN",
            Self::English => "en",
        }
    }

    pub(crate) fn parse(value: &str) -> Self {
        match value {
            "en" => Self::English,
            _ => Self::Chinese,
        }
    }
}

#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(test))]
static ENGLISH: AtomicBool = AtomicBool::new(false);

// 界面测试可并行运行，语言切换只影响当前测试。
#[cfg(test)]
thread_local! {
    static ENGLISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set(language: Language) {
    let english = language == Language::English;
    #[cfg(not(test))]
    ENGLISH.store(english, Ordering::Relaxed);
    #[cfg(test)]
    ENGLISH.set(english);
    // 两种 t! 形态都读上面的 ENGLISH 状态选择 locale，不依赖 rust-i18n 的进程级全局 locale，
    // 避免测试中语言状态互相污染。
}

pub fn is_english() -> bool {
    #[cfg(not(test))]
    return ENGLISH.load(Ordering::Relaxed);
    #[cfg(test)]
    ENGLISH.get()
}

#[macro_export]
macro_rules! tr {
    ($chinese:literal, $english:literal $(,)?) => {
        if $crate::locale::is_english() { $english } else { $chinese }
    };
    ($chinese:literal, $english:literal; $($args:tt)*) => {
        if $crate::locale::is_english() {
            format!($english, $($args)*)
        } else {
            format!($chinese, $($args)*)
        }
    };
}

#[cfg(test)]
mod i18n_tests {
    #[test]
    fn external_locale_lookup_and_locale_switch() {
        // 外部 YAML 表按语言查表；fallback 到中文源语言。
        super::set(super::Language::Chinese);
        assert_eq!(crate::t!("app.focus_time"), "专注时间");
        super::set(super::Language::English);
        assert_eq!(crate::t!("app.focus_time"), "Focus time");
        // 缺失 key 回退中文（key 本身）
        assert_eq!(crate::t!("app.no_such_key"), "app.no_such_key");
        super::set(super::Language::Chinese);
    }
}
