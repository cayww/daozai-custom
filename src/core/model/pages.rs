//! model 的页面排序与启动状态定义。
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum OrderedPage<'a> {
    Builtin(usize),
    Plugin(&'a str),
}

pub(crate) fn ordered_pages<'a>(
    builtin: &'a [usize],
    plugins: &'a [(String, usize)],
    discovered: impl Iterator<Item = &'a str> + 'a,
) -> impl Iterator<Item = OrderedPage<'a>> + 'a {
    (0..=builtin.len()).flat_map(move |slot| {
        plugins.iter().filter_map(move |(id, position)| (*position == slot).then_some(OrderedPage::Plugin(id)))
            .chain(builtin.get(slot).copied().map(OrderedPage::Builtin))
    }).chain(
        discovered.filter(move |id| !plugins.iter().any(|(saved, _)| saved == id))
            .map(OrderedPage::Plugin),
    )
}

/// 开机启动的真实状态。`DisabledByWindows` 是「注册表项还在、但被系统『启动应用』关掉」，
/// 这种情况不能简单当成「关闭」，否则用户点了开关也看不出区别。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutostartState {
    #[default]
    Off,
    On,
    DisabledByWindows,
}
