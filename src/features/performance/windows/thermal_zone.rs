//! Windows 内置热区温度兜底：不依赖 PawnIO 驱动或 Core Temp。
//! 用 PDH 读 `\Thermal Zone Information(*)\Temperature`（单位开尔文），
//! 取所有热区里的最高值转成摄氏度。热区温度常略低于 CPU 封装温度，
//! 作为「有读数」的兜底足够，精度不如 PawnIO/Core Temp。

use ::windows::{
    core::PCWSTR,
    Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_MORE_DATA,
    },
};
use ::windows::core::w;

pub(super) struct ThermalZone {
    query: isize,
    counter: isize,
    buffer: Vec<u64>,
}

impl ThermalZone {
    pub(super) fn open() -> Option<Self> {
        let mut zone = Self { query: 0, counter: 0, buffer: Vec::new() };
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut zone.query) } != 0 {
            return None;
        }
        if unsafe {
            PdhAddEnglishCounterW(
                zone.query,
                w!("\\Thermal Zone Information(*)\\Temperature"),
                0,
                &mut zone.counter,
            )
        } != 0
        {
            unsafe { PdhCloseQuery(zone.query) };
            return None;
        }
        // 先采一次打底。
        unsafe { PdhCollectQueryData(zone.query) };
        Some(zone)
    }

    /// 最高热区温度（摄氏度）。无有效热区返回 None。
    pub(super) fn read(&mut self) -> Option<f32> {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let (mut bytes, mut count) = (0u32, 0u32);
        let status = unsafe {
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None)
        };
        if status != PDH_MORE_DATA || bytes == 0 || count == 0 {
            return None;
        }
        self.buffer.resize((bytes as usize).div_ceil(8), 0);
        let items = self.buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if unsafe {
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items))
        } != 0
        {
            return None;
        }
        let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
        let hottest = items
            .iter()
            .filter(|i| i.FmtValue.CStatus <= 1)
            .map(|i| unsafe { i.FmtValue.Anonymous.doubleValue })
            .filter(|kelvin| kelvin.is_finite() && *kelvin > 0.0 && *kelvin < 500.0)
            .fold(f64::MIN, f64::max);
        // 开尔文转摄氏；热区计数器的有效范围很宽，只做基本防护。
        if hottest == f64::MIN {
            return None;
        }
        let celsius = (hottest - 273.15) as f32;
        (celsius > 0.0 && celsius <= 150.0).then_some(celsius)
    }
}

impl Drop for ThermalZone {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}
