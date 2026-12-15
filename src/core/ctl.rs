//! GPU 控件透镜槽位定义。
//!
//! 从 `app.rs` 搬出以收敛核心类型；`app.rs` 再导出保持旧路径。
/// `CTL_N` 是枚举总数（同帧发布的透镜数 ≤ `gpu_glass::MAX_CTL`=32：
/// 单页最多 10，翻页过渡会同时发布旧页与新页），`frame_for` 按槽位截断。
///
/// 以前只有歌词卡一块走 GPU，其余小控件用 egui 画的矢量玻璃片 —— 那种做法
/// 只有「像玻璃」的配色，没有真折射。现在全部走真折射，矢量玻璃片只在
/// 没有 GPU 玻璃 pass（普通皮肤、材质单 pass）时兜底。
/// 控件玻璃的槽位数（= `Ctl::ALL` 的长度；**同时可见数** ≤ `gpu_glass::MAX_CTL`）。
pub(crate) const CTL_N: usize = 39;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ctl {
    Gear,
    Lyric,
    Prev,
    Play,
    Next,
    Volume,
    IslandLyrics,
    NavL,
    NavR,
    Seek,
    Focus,
    Rest,
    /// 额度页「添加账号」（无账号时的引导按钮，quota_ui）。
    QuotaAdd,
    /// 日历页「＋ 新增」（calendar_ui）。
    CalAdd,
    /// 日程编辑器：全天开关 / 提醒分段（固定 5 槽，全天时只用前 2）/ 删除 / 取消 / 保存。
    CalAllDay,
    CalRem0,
    CalRem1,
    CalRem2,
    CalRem3,
    CalRem4,
    CalDelete,
    CalCancel,
    CalSave,
    /// 邮件页「全部/未读」的滑动指示器（Pack-v2 demo 的 tab：单透镜随弹簧滑动，
    /// 滑动时横向拉伸、按压果冻）。几何含弹簧位移与形变。
    MailTab,
    /// 邮件页「全部账号」筛选 chip（收件箱与回收站共用同一坐标）。
    MailAccount,
    /// 邮件页无账号时的「去添加」引导按钮（pages.rs page_mail 空态，quota_ui 的 QuotaAdd 同款）。
    MailSetup,
    /// 置物架页分栏的容器胶囊（ containerScale：切换时容器也跟着放大）。
    ShelfTabBar,
    /// 置物架页「置物架/剪贴板」分栏的滑动指示器（标签栏：单透镜随弹簧滑动+拉伸）。
    ShelfTab,
    /// 专注页刷新时间圆钮。
    FocusReset,
    /// 专注设置页「专注/休息」各一行的时间加减按钮。
    FocusMinus0,
    FocusPlus0,
    FocusMinus1,
    FocusPlus1,
    /// 健康提醒页共用「设置」按钮、喝水「喝一口」、久坐「起身了」。
    HealthSettings,
    WaterDrink,
    SitStand,
    /// 待办页顶部「添加」按钮（整卡内联新建后不再有「改一下」按钮）。
    TodoAdd,
    /// 天气页「日出 / 日落」入口卡（weather_ui::paint_forecast 的第四张 stat_tile）。
    /// 已有悬停提亮与按下微缩，是最自然的一块小透镜：GPU 接管后矢量端只跳过暖色底填充。
    WeatherSolar,
    /// 日照视图顶部的「返回天气」胶囊（weather_ui::paint_sun_times）。
    WeatherBack,
}

// 分栏容器/指示器的材质样式通过 Ctl.style 字段传给 shader（不依赖枚举序号）。
// 这里固定序号只是防止误改枚举顺序影响 ctl_geom 的其它硬编码索引。
const _: () = {
    assert!(Ctl::ShelfTabBar as usize == 26);
    assert!(Ctl::ShelfTab as usize == 27);
};

impl Ctl {
    pub(crate) const ALL: [Ctl; CTL_N] = [Ctl::Gear, Ctl::Lyric, Ctl::Prev, Ctl::Play, Ctl::Next, Ctl::Volume, Ctl::IslandLyrics, Ctl::NavL, Ctl::NavR, Ctl::Seek, Ctl::Focus, Ctl::Rest, Ctl::QuotaAdd, Ctl::CalAdd, Ctl::CalAllDay, Ctl::CalRem0, Ctl::CalRem1, Ctl::CalRem2, Ctl::CalRem3, Ctl::CalRem4, Ctl::CalDelete, Ctl::CalCancel, Ctl::CalSave, Ctl::MailTab, Ctl::MailAccount, Ctl::MailSetup, Ctl::ShelfTabBar, Ctl::ShelfTab, Ctl::FocusReset, Ctl::FocusMinus0, Ctl::FocusPlus0, Ctl::FocusMinus1, Ctl::FocusPlus1, Ctl::HealthSettings, Ctl::WaterDrink, Ctl::SitStand, Ctl::TodoAdd, Ctl::WeatherSolar, Ctl::WeatherBack];
    pub(crate) fn idx(self) -> usize { self as usize }
    /// 日程编辑器提醒分段的槽位下标（CalRem0..4）。
    pub(crate) fn rem_index(self) -> usize { self as usize - Ctl::CalRem0 as usize }
    /// 放大镜倍数（指示器类 1.12、小开关珠 1.25 这个量级）。圆片给得多一点，
    /// 胶囊给得少 —— 长条上放大会露出「被拉宽」的假象。
    pub(crate) fn mag(self) -> f32 {
        match self { Ctl::IslandLyrics => 1.06, Ctl::Seek => 1.9, _ => 1.12 }
    }
    /// 材质 `Frame.ctl_spring.w` 的角色编号（对齐 `docs/plugins/gpu-material.md` 附录）。
    /// 附录之外的新控件（设置页按钮、健康页、天气等）暂归 0（未分类）。
    pub(crate) fn role(self) -> u32 {
        match self {
            Ctl::Gear => 1,
            Ctl::Lyric => 2,
            Ctl::Prev => 3,
            Ctl::Play => 4,
            Ctl::Next => 5,
            Ctl::Volume => 6,
            Ctl::IslandLyrics => 7,
            Ctl::NavL => 8,
            Ctl::NavR => 9,
            Ctl::Seek => 10,
            Ctl::Focus => 11,
            Ctl::Rest => 12,
            Ctl::QuotaAdd => 13,
            Ctl::CalAdd => 14,
            Ctl::CalAllDay => 15,
            Ctl::CalRem0 | Ctl::CalRem1 | Ctl::CalRem2 | Ctl::CalRem3 | Ctl::CalRem4 => 16,
            Ctl::CalDelete => 17,
            Ctl::CalCancel => 18,
            Ctl::CalSave => 19,
            Ctl::MailSetup => 20,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_roles_follow_material_protocol_appendix() {
        assert_eq!(Ctl::Gear.role(), 1);
        assert_eq!(Ctl::Play.role(), 4);
        assert_eq!(Ctl::Seek.role(), 10);
        assert_eq!(Ctl::CalRem2.role(), 16, "提醒分段共用 16");
        assert_eq!(Ctl::MailSetup.role(), 20);
        // 附录之外的扩展控件暂归未分类 0。
        assert_eq!(Ctl::HealthSettings.role(), 0);
        assert_eq!(Ctl::WeatherBack.role(), 0);
    }
}

