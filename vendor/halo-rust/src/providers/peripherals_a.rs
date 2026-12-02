//! 外设协议组 A：从上游 halo-battery v1.19.7 `feedback_receivers.py` 逐字移植。
//!
//! 本文件只翻译下列 Python provider（协议出处见各常量/函数旁的注释）：
//! - RogFalchionWirelessProvider（G-Helper Falchion.cs，0B05:193E / iface 1）
//! - RogDeltaIiProvider（ROGDeltaTray protocol.md，0B05:1AFA / iface 3）
//! - RogCetraSpeedNovaProvider（G-Helper CetraSpeedNova.cs，0B05:1AD3）
//! - XiaomiGamingMouse2Provider（小米网页驱动 M002，2717:5111 / FFEF:0000）
//! - XiaomiMouse4ProProvider（小米网页驱动 M001，2717:50FC / FF03:0000）
//! - AtkN9V2UltraProvider（ATK HUB 0x55 报告，373B:12D6 / FF90:0001）
//! - AtkNanoMProvider（ATK HUB CompX，373B:12E9）
//! - HyperXStingerCoreProvider（HyperBatteryMonitor CloudStingerCoreWirelessDevice.cs，03F0:0A93）
//! - EweadnS9ProProvider（myfinder-device-battery #315，372E:1026）
//! - IpiQiProProvider（IPI controlhub 网页驱动，3554:FB4F / FF02:0002）
//! - MachenikeL8MaxProvider（岛仔 issue #267，369B:0044 / FFA0:0002）
//! - FlydigiApex5Provider（openflydigi motion.py，37D7:2501 / FFA0:0001）
//! - AulaF87ProV2DProvider（aula_keyboard.py，0C45:FEFE / FF60:0061 / iface 3）
//! - HecateG4mProProvider（EDIFIER HECATE Connect 0x47E6C0，320F:7063 / FF1C:0092）
//!
//! 请求字节、回包校验、电量/充电解析均照搬 Python 源码；长度 > 100 的电量一律丢弃，
//! 充电状态无法判断时给 None。Python 的 report_proof（HID report descriptor 校验）
//! 不在 Rust 侧实现，按 VID/PID/usage/interface 匹配。time.sleep 重试改为 deadline 循环。

use crate::hid::{Collection, Handle};
use crate::protocol::parse_instance_vid_pid;
use crate::providers::{Provider, Status};
use std::time::{Duration, Instant};

const IO_TIMEOUT: Duration = Duration::from_millis(300);
const HECATE_TIMEOUT: Duration = Duration::from_millis(1400);

/// 一条读数：(电量, 充电状态)。None 表示该项无法判断。
type Sample = (Option<u8>, Option<bool>);
type SampleDecode = fn(&[u8]) -> Option<Sample>;

/// 用前导零补齐到固定报表长度，严格对应 Python 的 `.ljust(n, b"\0")`。
const fn frame<const N: usize>(prefix: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    let mut i = 0;
    while i < prefix.len() && i < N {
        out[i] = prefix[i];
        i += 1;
    }
    out
}

// ---- 请求常量（字节严格来自 Python 源码）----
// feedback_receivers.py: MachenikeL8MaxProvider.read_battery
const L8_MAX_REQUEST: [u8; 64] = frame(&[0xa0, 0x02]);
// feedback_receivers.py: RogFalchionWirelessProvider.read_battery
const FALCHION_REQUEST: [u8; 65] = frame(&[0x00, 0x12, 0x01]);
// feedback_receivers.py: _RogHeadsetProvider.read_battery
const ROG_LEVEL_REQUEST: [u8; 64] = frame(&[0xcc, 0x12, 0x07]);
const ROG_CHARGING_REQUEST: [u8; 64] = frame(&[0xcc, 0x12, 0x08]);
// feedback_receivers.py: XiaomiMouse4ProProvider.read_battery
const XIAOMI_M4_REQUEST: [u8; 33] = frame(&[0x00, 0x00, 0x16]);
// feedback_receivers.py: XiaomiGamingMouse2Provider.read_battery
const XIAOMI_G2_REQUEST: [u8; 64] = frame(&[0x05, 0x01, 0x16]);
// feedback_receivers.py: EweadnS9ProProvider.read_battery
const EWEADN_S9_REQUEST: [u8; 64] = frame(&[0x03, 0x20, 0x50, 0x00, 0x00, 0x4f, 0x81]);
// feedback_receivers.py: AtkN9V2UltraProvider.read_battery
const ATK_N9_REQUEST: [u8; 64] = frame(&[0x55, 0x65, 0x01]);
// feedback_receivers.py: FlydigiApex5Provider.read_battery
const APEX5_REQUEST: [u8; 32] = frame(&[0x03, 0x5a, 0xa5, 0x01, 0x02, 0x03]);
// feedback_receivers.py: AulaF87ProV2DProvider.read_battery
const AULA_REQUEST: [u8; 33] = frame(&[0x00, 0xaa, 0x10, 0x18]);
// feedback_receivers.py: HecateG4mProProvider.read_battery
const HECATE_REQUEST: [u8; 64] = frame(&[0x04, 0x20, 0x00, 0x1a, 0x06]);
// feedback_receivers.py: HyperXStingerCoreProvider._STINGER_CONNECTION / _STINGER_BATTERY
const STINGER_CONNECTION: [u8; 20] = [
    0xff, 0x07, 0x00, 0xfd, 0x04, 0x00, 0x00, 0x02, 0x82, 0x03, 0x05, 0x29, 0x0f, 0x00, 0x00,
    0x03, 0x68, 0x10, 0x00, 0x00,
];
const STINGER_BATTERY: [u8; 12] = [
    0xff, 0x07, 0x00, 0xfd, 0x04, 0x0c, 0xf1, 0x02, 0x01, 0x04, 0xf0, 0x0c,
];

// ---- 集合筛选：对应 Python matches() 的 receiver / usage / interfaces / identity_string ----

enum Iface {
    Any,
    Exact(u8),
    /// Python interfaces = (0, -1)：单接口设备可能省略 MI_00。
    ZeroOrNone,
}

struct Selector {
    vid: u16,
    pid: u16,
    /// None 表示 Python usage = None（不限制）。
    page: Option<u16>,
    usage: Option<u16>,
    iface: Iface,
    /// Python identity_string = ("product_string", 期望值)，casefold + strip。
    product: Option<&'static str>,
}

impl Selector {
    fn matches(&self, col: &Collection) -> bool {
        if col.vid != self.vid || col.pid != self.pid {
            return false;
        }
        if self.page.is_some_and(|p| col.usage_page != p) {
            return false;
        }
        if self.usage.is_some_and(|u| col.usage != u) {
            return false;
        }
        match self.iface {
            Iface::Any => {}
            Iface::Exact(i) => {
                if col.interface != Some(i) {
                    return false;
                }
            }
            Iface::ZeroOrNone => {
                if !col.interface.is_none_or(|v| v == 0) {
                    return false;
                }
            }
        }
        if let Some(expected) = self.product {
            // Python: (row.get(key) or "").strip().casefold() == expected
            if col.product.trim().to_lowercase() != expected {
                return false;
            }
        }
        true
    }
}

struct Identity {
    key: &'static str,
    name: &'static str,
    kind: &'static str,
    approximate: bool,
}

fn make_status(id: &Identity, sample: Sample) -> Status {
    let mut st = Status::new(id.key, id.name);
    st.kind = id.kind.into();
    st.source = id.key.into();
    st.level = sample.0;
    st.charging = sample.1;
    st.charging_known = sample.1.is_some();
    st.approximate = id.approximate;
    st
}

// ---- I/O 帮助函数：对应 Python _read_interrupt_battery / feature 查询 ----

/// 打开匹配集合，写请求后在 deadline 内最多读 max_reports 帧并尝试解码。
/// Windows 的无编号报告偶尔带前导 0，先按原帧解码，再尝试剥掉前导 0。
fn interrupt_query<T>(
    collections: &[Collection],
    selector: &Selector,
    request: &[u8],
    timeout: Duration,
    max_reports: usize,
    mut decode: impl FnMut(&[u8]) -> Option<T>,
) -> Option<T> {
    for col in collections.iter().filter(|c| selector.matches(c)) {
        let Some(mut handle) = col.open() else { continue };
        let deadline = Instant::now() + timeout;
        if !handle.write(request, deadline) {
            continue;
        }
        for _ in 0..max_reports {
            if Instant::now() >= deadline {
                break;
            }
            let Some(frame) = handle.read(deadline) else { break };
            if let Some(value) = decode(&frame) {
                return Some(value);
            }
            if frame.first() == Some(&0) {
                if let Some(value) = decode(&frame[1..]) {
                    return Some(value);
                }
            }
        }
    }
    None
}

/// Feature 写 + sleep(settle) + get_feature(report_id)，最多 attempts 次。
fn feature_query(
    collections: &[Collection],
    selector: &Selector,
    request: &[u8],
    report_id: u8,
    settle: Duration,
    attempts: usize,
    decode: SampleDecode,
) -> Option<Sample> {
    for col in collections.iter().filter(|c| selector.matches(c)) {
        if col.feature_len < request.len() {
            continue;
        }
        let Some(mut handle) = col.open() else { continue };
        let deadline = Instant::now() + Duration::from_millis(400);
        if !handle.set_feature(request, deadline) {
            continue;
        }
        if !settle.is_zero() {
            std::thread::sleep(settle);
        }
        for _ in 0..attempts {
            if Instant::now() >= deadline {
                break;
            }
            let Some(frame) = handle.get_feature(report_id, deadline) else { break };
            if let Some(sample) = decode(&frame) {
                return Some(sample);
            }
            if frame.first() == Some(&0) {
                if let Some(sample) = decode(&frame[1..]) {
                    return Some(sample);
                }
            }
        }
    }
    None
}

enum Protocol {
    /// 单条中断写读。
    Interrupt {
        request: &'static [u8],
        decode: SampleDecode,
        timeout: Duration,
        max_reports: usize,
    },
    /// 电量与充电分两次中断查询（ROG 耳机）。
    TwoStep {
        level_request: &'static [u8],
        level_decode: fn(&[u8]) -> Option<u8>,
        charge_request: &'static [u8],
        charge_decode: fn(&[u8]) -> Option<bool>,
    },
    /// Feature 写 + get_feature 读。
    Feature {
        request: &'static [u8],
        report_id: u8,
        settle: Duration,
        attempts: usize,
        decode: SampleDecode,
    },
}

struct Peripheral {
    selector: Selector,
    identity: Identity,
    protocol: Protocol,
}

impl Peripheral {
    fn read(&self, collections: &[Collection]) -> Option<Sample> {
        match &self.protocol {
            Protocol::Interrupt {
                request,
                decode,
                timeout,
                max_reports,
            } => interrupt_query(
                collections,
                &self.selector,
                request,
                *timeout,
                *max_reports,
                *decode,
            ),
            Protocol::TwoStep {
                level_request,
                level_decode,
                charge_request,
                charge_decode,
            } => {
                let level = interrupt_query(
                    collections,
                    &self.selector,
                    level_request,
                    IO_TIMEOUT,
                    8,
                    |frame| level_decode(frame),
                )?;
                let charging = interrupt_query(
                    collections,
                    &self.selector,
                    charge_request,
                    IO_TIMEOUT,
                    8,
                    |frame| charge_decode(frame),
                );
                Some((Some(level), charging))
            }
            Protocol::Feature {
                request,
                report_id,
                settle,
                attempts,
                decode,
            } => feature_query(
                collections,
                &self.selector,
                request,
                *report_id,
                *settle,
                *attempts,
                *decode,
            ),
        }
    }
}

impl Provider for Peripheral {
    fn name(&self) -> &'static str {
        self.identity.key
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        let Some((vid, pid)) = parse_instance_vid_pid(instance) else {
            return Vec::new();
        };
        if vid != self.selector.vid || pid != self.selector.pid {
            return Vec::new();
        }
        self.read(collections)
            .map(|sample| vec![make_status(&self.identity, sample)])
            .unwrap_or_default()
    }
}

// ---- 解码函数（逐字照搬 Python 的索引与校验）----

/// _decode_l8_max：按本体 ID、ASCII 序列号和固定长度记录的边界解析。
fn decode_l8_max(reply: &[u8]) -> Option<Sample> {
    if reply.len() != 64 || !reply.starts_with(&[0xa1, 0x02, 0x04, 0x01, 0x00, 0x38][..]) {
        return None;
    }
    let payload = &reply[6..];
    let mut offset = 0usize;
    let mut identified = false;
    let mut level: Option<u8> = None;
    while offset < payload.len() {
        let marker = payload.get(offset..offset + 2).unwrap_or(&[]);
        offset += 2;
        if *marker == [0x02u8, 0x11][..] {
            if identified || payload.get(offset..offset + 4) != Some(&[0x43u8, 0x00, 0x9b, 0x36][..]) {
                return None;
            }
            identified = true;
            offset += 4;
        } else if *marker == [0x02u8, 0x13][..] {
            let start = offset;
            while offset < payload.len() && (0x20..=0x7e).contains(&payload[offset]) {
                offset += 1;
            }
            if start == offset {
                return None;
            }
            if offset < payload.len() && payload[offset] == 0 {
                offset += 1;
            }
        } else if *marker == [0x02u8, 0x25][..] || *marker == [0x02u8, 0x26][..] {
            if offset == payload.len() {
                return None;
            }
            if *marker == [0x02u8, 0x25][..] {
                if level.is_some() || payload[offset] > 100 {
                    return None;
                }
                level = Some(payload[offset]);
            }
            offset += 1;
        } else {
            // 未知记录无法安全跳过；此前已解析的字段仍有明确边界。
            break;
        }
    }
    if identified {
        level.map(|value| (Some(value), None))
    } else {
        None
    }
}

/// compx.checksum：`(0x55 - sum(payload)) % 256`，rem_euclid 复刻 Python 非负取模。
fn compx_checksum(payload: &[u8]) -> u8 {
    let sum: i32 = payload.iter().map(|&b| i32::from(b)).sum();
    (0x55i32 - sum).rem_euclid(256) as u8
}

/// compx.make_request：`08 04 00 ... + checksum`，共 17 字节。
fn compx_make_request() -> [u8; 17] {
    let mut report = [0u8; 17];
    report[0] = 0x08;
    report[1] = 0x04;
    report[16] = compx_checksum(&report[..16]);
    report
}

/// compx.make_request 的逐字节结果：0x55 - (0x08 + 0x04) = 0x49。
const COMPX_REQUEST: [u8; 17] = [
    0x08, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x49,
];

/// compx.parse_power：0x08 头 + 0x04 命令 + 校验和 + 0..100 电量。
fn compx_parse_power(reply: &[u8]) -> Option<(u8, bool)> {
    if reply.len() < 17 {
        return None;
    }
    let frame = &reply[..17];
    if frame[0] != 0x08 || frame[1] != 0x04 {
        return None;
    }
    if frame[16] != compx_checksum(&frame[..16]) {
        return None;
    }
    if frame[6] > 100 {
        return None;
    }
    Some((frame[6], frame[7] != 0))
}

/// _decode_ipi_qi_pro_online：返回 True 表示在线。
fn decode_ipi_online(reply: &[u8]) -> Option<bool> {
    if reply.len() != 17 || !reply.starts_with(&[0x08, 0x03, 0x00][..]) {
        return None;
    }
    if ![0u8, 1].contains(&reply[6]) {
        return None;
    }
    if !reply[3..16].iter().any(|&b| b != 0) {
        return None;
    }
    if reply[16] != compx_checksum(&reply[..16]) {
        return None;
    }
    Some(reply[6] == 1)
}

/// IpiQiProProvider 的在线查询请求：`08 03` + 14 个零 + checksum。
fn ipi_online_request() -> [u8; 17] {
    let mut request = [0u8; 17];
    request[0] = 0x08;
    request[1] = 0x03;
    request[16] = compx_checksum(&request[..16]);
    request
}

/// _decode_compx_power：电量取 compx.parse_power，充电 0/1 可判断，其余为 None。
fn decode_compx_power(reply: &[u8]) -> Option<Sample> {
    if reply.len() != 17 || !reply.starts_with(&[0x08, 0x04, 0x00][..]) {
        return None;
    }
    if reply == compx_make_request() {
        return None;
    }
    let (level, _) = compx_parse_power(reply)?;
    let charging = match reply[7] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    Some((Some(level), charging))
}

/// _decode_apex5：0–5 档电量，读数为估算值。
fn decode_apex5(reply: &[u8]) -> Option<Sample> {
    if reply.len() != 32 || !reply.starts_with(&[0x04, 0x5a, 0xa5, 0x01, 0x01, 0x00][..]) {
        return None;
    }
    if ![128u8, 129, 133, 134].contains(&reply[6]) || ![1u8, 2].contains(&reply[7]) {
        return None;
    }
    let charging = reply[12] / 16;
    let tier = reply[12] % 16;
    if charging == 1 && tier <= 6 {
        return Some((None, Some(true)));
    }
    if charging == 0 && tier <= 5 {
        return Some((Some(tier * 20), Some(false)));
    }
    None
}

/// RogFalchionWirelessProvider.read_battery 内联 decode。
fn decode_falchion(reply: &[u8]) -> Option<Sample> {
    let mut prefixed = Vec::new();
    let frame: &[u8] = if reply.len() == 64 {
        prefixed.push(0u8);
        prefixed.extend_from_slice(reply);
        prefixed.as_slice()
    } else {
        reply
    };
    if frame.len() != 65 || !frame.starts_with(&[0x00, 0x12, 0x01][..]) {
        return None;
    }
    let level = frame[11];
    let charging = frame[9];
    if level > 100 || (level == 0 && charging != 1) {
        return None;
    }
    let charging = match charging {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    Some((Some(level), charging))
}

/// _decode_delta_ii_level。
fn decode_delta_level(reply: &[u8]) -> Option<u8> {
    if reply.len() != 64 || !reply.starts_with(&[0xcc, 0x12, 0x07][..]) {
        return None;
    }
    if reply[5..7] == [0xffu8, 0xaa][..] {
        return None;
    }
    if (1..=100).contains(&reply[6]) {
        Some(reply[6])
    } else {
        None
    }
}

/// _decode_delta_ii_charging。
fn decode_delta_charging(reply: &[u8]) -> Option<bool> {
    if reply.len() != 64 || !reply.starts_with(&[0xcc, 0x12, 0x08][..]) {
        return None;
    }
    match reply[5] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// _decode_cetra_level：左右耳独立，取有读数耳机里的较低值。
fn decode_cetra_level(reply: &[u8]) -> Option<u8> {
    if reply.len() != 64 || !reply.starts_with(&[0xcc, 0x12, 0x07][..]) {
        return None;
    }
    if reply[5..7] == [0xffu8, 0xaa][..] {
        return None;
    }
    reply[6..8]
        .iter()
        .copied()
        .filter(|level| (1..=100).contains(level))
        .min()
}

/// _decode_cetra_charging。
fn decode_cetra_charging(reply: &[u8]) -> Option<bool> {
    if reply.len() != 64 || !reply.starts_with(&[0xcc, 0x12, 0x08][..]) {
        return None;
    }
    if reply[5..7] == [0xffu8, 0xaa][..] || reply[5] == 0xff {
        return None;
    }
    Some(reply[5] & 0x03 != 0)
}

/// _decode_xiaomi_mouse_4_pro：无充电字段。
fn decode_xiaomi_m4(reply: &[u8]) -> Option<Sample> {
    if reply.len() == 32
        && reply.starts_with(&[0x00, 0x16, 0x02, 0x01][..])
        && (1..=100).contains(&reply[4])
    {
        Some((Some(reply[4]), None))
    } else {
        None
    }
}

/// _decode_xiaomi_gaming_mouse_2。
fn decode_xiaomi_g2(reply: &[u8]) -> Option<Sample> {
    if reply.len() != 64
        || reply[0] != 5
        || ![0u8, 1, 60].contains(&reply[2])
        || reply[3] != 0x16
        || !(1..=100).contains(&reply[6])
    {
        return None;
    }
    let charging = match reply[5] {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    };
    Some((Some(reply[6]), charging))
}

/// EweadnS9ProProvider.read_battery 内联 decode：16/64 字节两种回包。
fn decode_eweadn_s9(reply: &[u8]) -> Option<Sample> {
    if ![16usize, 64].contains(&reply.len()) || reply[0] != 3 || reply[2] != 0 {
        return None;
    }
    if reply.len() == 16 {
        if reply[1] != 0x50 || reply[5] != 1 {
            return None;
        }
    } else if reply[4] != 0 || !(7..=58).contains(&reply[3]) {
        return None;
    }
    let level = reply[6] & 0x7f;
    let charging = reply[6] & 0x80 != 0;
    if level <= 100 && (level != 0 || charging) {
        Some((Some(level), Some(charging)))
    } else {
        None
    }
}

/// AtkN9V2UltraProvider.read_battery 内联 decode；size 为集合声明的输入长度。
fn decode_atk_n9(reply: &[u8]) -> Option<Sample> {
    if !(22..=64).contains(&reply.len()) || !reply.starts_with(&[0x55, 0x65][..]) {
        return None;
    }
    if reply[2] > 100 || ![2u8, 3, 4].contains(&reply[3]) {
        return None;
    }
    Some((Some(reply[2]), Some(reply[3] == 3)))
}

/// AulaF87ProV2DProvider.decode。
fn decode_aula(reply: &[u8]) -> Option<Sample> {
    if reply.len() != 32
        || !reply.starts_with(&[0x55, 0x10, 0x18, 0x00][..])
        || !(1..=100).contains(&reply[25])
    {
        return None;
    }
    Some((Some(reply[25]), None))
}

/// HecateG4mProProvider.decode。
fn decode_hecate(reply: &[u8]) -> Option<Sample> {
    if reply.len() != 64 || reply[0] != 4 || reply[3] != 0x1a {
        return None;
    }
    if matches!(reply[7], 0xfe | 0xff) || !(1..=100).contains(&reply[8]) {
        return None;
    }
    Some((Some(reply[8]), None))
}

// ---- HyperX Stinger Core 的电压曲线换算 ----
// HyperBatteryMonitor CloudStingerCoreWirelessDevice.cs：每 10% 一个电压标定点。
const STINGER_DISCHARGE_MV: [f64; 11] = [
    3517.4, 3650.8, 3699.8, 3738.1, 3763.3, 3784.7, 3838.1, 3905.2, 3954.2, 4042.3, 4120.5,
];
const STINGER_CHARGE_MV: [f64; 11] = [
    3400.0, 3830.9, 3870.7, 3916.2, 3929.9, 3945.6, 3967.4, 4000.0, 4049.7, 4090.0, 4130.0,
];

/// _decode_stinger_connection。
fn decode_stinger_connection(reply: &[u8]) -> Option<bool> {
    if reply.len() < 12 || reply[0] != 0xff {
        return None;
    }
    if reply[1..3] == [0x01u8, 0x00][..] || reply[1..3] == [0x12u8, 0x05][..] {
        return None;
    }
    if !reply[1..].iter().any(|&b| b != 0) || reply.starts_with(&STINGER_CONNECTION) {
        return None;
    }
    match reply[11] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// _decode_stinger_battery。
fn decode_stinger_battery(reply: &[u8]) -> Option<Sample> {
    if reply.len() < 13 || !reply.starts_with(&[0xff, 0x12, 0x05][..]) {
        return None;
    }
    let state = reply[9];
    if state == 6 {
        return Some((Some(100), Some(false)));
    }
    let mv = f64::from(u16::from_le_bytes([reply[11], reply[12]]));
    if ![3u8, 5].contains(&state) || !(2500.0..=5000.0).contains(&mv) {
        return None;
    }
    let charging = state == 5;
    let curve = if charging {
        &STINGER_CHARGE_MV
    } else {
        &STINGER_DISCHARGE_MV
    };
    if mv <= curve[0] {
        return Some((Some(0), Some(charging)));
    }
    for tier in 0..curve.len() - 1 {
        let (low, high) = (curve[tier], curve[tier + 1]);
        if mv <= high {
            let level = (10.0 * (tier as f64 + (mv - low) / (high - low))) as u8;
            return Some((Some(level), Some(charging)));
        }
    }
    Some((Some(100), Some(charging)))
}

/// Stinger 的两步 Feature 查询：写命令后最多 10 次 get_feature(0xFF, size)。
fn stinger_query<T>(
    handle: &mut Handle,
    command: &[u8],
    size: usize,
    deadline: Instant,
    mut decode: impl FnMut(&[u8]) -> Option<T>,
) -> Option<T> {
    let mut request = vec![0u8; size];
    request[..command.len()].copy_from_slice(command);
    if !handle.set_feature(&request, deadline) {
        return None;
    }
    for _ in 0..10 {
        if Instant::now() >= deadline {
            break;
        }
        let Some(frame) = handle.get_feature(0xff, deadline) else { continue };
        if let Some(value) = decode(&frame) {
            return Some(value);
        }
    }
    None
}

/// IpiQiProProvider：先查在线，再查 CompX 电量。
struct IpiQiPro;

impl Provider for IpiQiPro {
    fn name(&self) -> &'static str {
        "ipi_qi_pro"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        let Some((vid, pid)) = parse_instance_vid_pid(instance) else {
            return Vec::new();
        };
        if (vid, pid) != (0x3554, 0xfb4f) {
            return Vec::new();
        }
        let selector = Selector {
            vid: 0x3554,
            pid: 0xfb4f,
            page: Some(0xff02),
            usage: Some(0x0002),
            iface: Iface::Exact(1),
            product: None,
        };
        let online_request = ipi_online_request();
        let Some(online) = interrupt_query(
            collections,
            &selector,
            &online_request,
            IO_TIMEOUT,
            8,
            decode_ipi_online,
        ) else {
            return Vec::new();
        };
        if !online {
            return Vec::new();
        }
        let request = compx_make_request();
        let Some(sample) = interrupt_query(
            collections,
            &selector,
            &request,
            IO_TIMEOUT,
            8,
            decode_compx_power,
        ) else {
            return Vec::new();
        };
        let identity = Identity {
            key: "ipi_qi_pro",
            name: "IPI 奇 Pro",
            kind: "mouse",
            approximate: false,
        };
        vec![make_status(&identity, sample)]
    }
}

/// HyperXStingerCoreProvider：Feature 长度 32..=128，先确认连接再换算电压。
struct HyperXStingerCore;

impl Provider for HyperXStingerCore {
    fn name(&self) -> &'static str {
        "hyperx_stinger_core"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        let Some((vid, pid)) = parse_instance_vid_pid(instance) else {
            return Vec::new();
        };
        if (vid, pid) != (0x03f0, 0x0a93) {
            return Vec::new();
        }
        let selector = Selector {
            vid: 0x03f0,
            pid: 0x0a93,
            page: Some(0xff00),
            usage: Some(1),
            iface: Iface::Any,
            product: None,
        };
        for col in collections.iter().filter(|c| selector.matches(c)) {
            let size = col.feature_len;
            if !(32..=128).contains(&size) {
                continue;
            }
            let Some(mut handle) = col.open() else { continue };
            let deadline = Instant::now() + Duration::from_millis(600);
            let Some(_online) = stinger_query(
                &mut handle,
                &STINGER_CONNECTION,
                size,
                deadline,
                decode_stinger_connection,
            ) else {
                continue;
            };
            let Some(sample) = stinger_query(
                &mut handle,
                &STINGER_BATTERY,
                size,
                deadline,
                decode_stinger_battery,
            ) else {
                continue;
            };
            let identity = Identity {
                key: "hyperx_stinger_core",
                name: "HyperX Cloud Stinger Core Wireless",
                kind: "headset",
                approximate: true,
            };
            return vec![make_status(&identity, sample)];
        }
        Vec::new()
    }
}

pub fn all_providers() -> Vec<Box<dyn Provider>> {
    vec![
        // MachenikeL8MaxProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x369b,
                pid: 0x0044,
                page: Some(0xffa0),
                usage: Some(0x0002),
                iface: Iface::ZeroOrNone,
                product: Some("l8 max"),
            },
            identity: Identity {
                key: "machenike_l8_max",
                name: "机械师 L8 Max",
                kind: "mouse",
                approximate: false,
            },
            protocol: Protocol::Interrupt {
                request: &L8_MAX_REQUEST,
                decode: decode_l8_max,
                timeout: IO_TIMEOUT,
                max_reports: 8,
            },
        }),
        // RogFalchionWirelessProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x0b05,
                pid: 0x193e,
                page: None,
                usage: None,
                iface: Iface::Exact(1),
                product: None,
            },
            identity: Identity {
                key: "rog_falchion_wireless",
                name: "ROG 魔导士",
                kind: "keyboard",
                approximate: false,
            },
            protocol: Protocol::Interrupt {
                request: &FALCHION_REQUEST,
                decode: decode_falchion,
                timeout: IO_TIMEOUT,
                max_reports: 8,
            },
        }),
        // RogDeltaIiProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x0b05,
                pid: 0x1afa,
                page: Some(0xff00),
                usage: Some(0x0001),
                iface: Iface::Exact(3),
                product: None,
            },
            identity: Identity {
                key: "rog_delta_ii",
                name: "ROG Delta II",
                kind: "headset",
                approximate: false,
            },
            protocol: Protocol::TwoStep {
                level_request: &ROG_LEVEL_REQUEST,
                level_decode: decode_delta_level,
                charge_request: &ROG_CHARGING_REQUEST,
                charge_decode: decode_delta_charging,
            },
        }),
        // RogCetraSpeedNovaProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x0b05,
                pid: 0x1ad3,
                page: Some(0xff00),
                usage: Some(0x0001),
                iface: Iface::Any,
                product: None,
            },
            identity: Identity {
                key: "rog_cetra_speednova",
                name: "ROG 降临 TWS SpeedNova",
                kind: "headset",
                approximate: false,
            },
            protocol: Protocol::TwoStep {
                level_request: &ROG_LEVEL_REQUEST,
                level_decode: decode_cetra_level,
                charge_request: &ROG_CHARGING_REQUEST,
                charge_decode: decode_cetra_charging,
            },
        }),
        // XiaomiMouse4ProProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x2717,
                pid: 0x50fc,
                page: Some(0xff03),
                usage: Some(0),
                iface: Iface::Exact(2),
                product: None,
            },
            identity: Identity {
                key: "xiaomi_mouse_4_pro",
                name: "小米鼠标 4 Pro",
                kind: "mouse",
                approximate: false,
            },
            protocol: Protocol::Interrupt {
                request: &XIAOMI_M4_REQUEST,
                decode: decode_xiaomi_m4,
                timeout: IO_TIMEOUT,
                max_reports: 8,
            },
        }),
        // XiaomiGamingMouse2Provider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x2717,
                pid: 0x5111,
                page: Some(0xffef),
                usage: Some(0),
                iface: Iface::Any,
                product: None,
            },
            identity: Identity {
                key: "xiaomi_gaming_mouse_2",
                name: "小米电竞鼠标 2",
                kind: "mouse",
                approximate: false,
            },
            protocol: Protocol::Feature {
                request: &XIAOMI_G2_REQUEST,
                report_id: 5,
                settle: Duration::from_millis(100),
                attempts: 1,
                decode: decode_xiaomi_g2,
            },
        }),
        // EweadnS9ProProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x372e,
                pid: 0x1026,
                page: None,
                usage: None,
                iface: Iface::Any,
                product: None,
            },
            identity: Identity {
                key: "eweadn_s9_pro",
                name: "前行者 S9 Pro",
                kind: "mouse",
                approximate: false,
            },
            protocol: Protocol::Feature {
                request: &EWEADN_S9_REQUEST,
                report_id: 3,
                settle: Duration::from_millis(100),
                attempts: 1,
                decode: decode_eweadn_s9,
            },
        }),
        // AtkN9V2UltraProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x373b,
                pid: 0x12d6,
                page: Some(0xff90),
                usage: Some(1),
                iface: Iface::Any,
                product: None,
            },
            identity: Identity {
                key: "atk_n9_v2_ultra",
                name: "ATK N9 V2 Ultra",
                kind: "headset",
                approximate: false,
            },
            protocol: Protocol::Interrupt {
                request: &ATK_N9_REQUEST,
                decode: decode_atk_n9,
                timeout: IO_TIMEOUT,
                max_reports: 8,
            },
        }),
        // AtkNanoMProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x373b,
                pid: 0x12e9,
                page: None,
                usage: None,
                iface: Iface::Any,
                product: None,
            },
            identity: Identity {
                key: "atk_nano_m",
                name: "ATK 8K Nano-M",
                kind: "mouse",
                approximate: false,
            },
            protocol: Protocol::Interrupt {
                request: &COMPX_REQUEST,
                decode: decode_compx_power,
                timeout: IO_TIMEOUT,
                max_reports: 8,
            },
        }),
        // FlydigiApex5Provider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x37d7,
                pid: 0x2501,
                page: Some(0xffa0),
                usage: Some(0x0001),
                iface: Iface::Exact(2),
                product: None,
            },
            identity: Identity {
                key: "flydigi_apex5",
                name: "飞智 APEX5",
                kind: "gamepad",
                approximate: true,
            },
            protocol: Protocol::Interrupt {
                request: &APEX5_REQUEST,
                decode: decode_apex5,
                timeout: IO_TIMEOUT,
                max_reports: 128,
            },
        }),
        // AulaF87ProV2DProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x0c45,
                pid: 0xfefe,
                page: Some(0xff60),
                usage: Some(0x0061),
                iface: Iface::Exact(3),
                product: Some("aula f87prov2d dongle"),
            },
            identity: Identity {
                key: "aula_f87_pro_v2d",
                name: "狼蛛 F87 Pro V2D",
                kind: "keyboard",
                approximate: false,
            },
            protocol: Protocol::Interrupt {
                request: &AULA_REQUEST,
                decode: decode_aula,
                timeout: IO_TIMEOUT,
                max_reports: 8,
            },
        }),
        // HecateG4mProProvider
        Box::new(Peripheral {
            selector: Selector {
                vid: 0x320f,
                pid: 0x7063,
                page: Some(0xff1c),
                usage: Some(0x0092),
                iface: Iface::Any,
                product: Some("hecate g4m pro"),
            },
            identity: Identity {
                key: "hecate_g4m_pro",
                name: "漫步者 HECATE G4M PRO",
                kind: "mouse",
                approximate: false,
            },
            protocol: Protocol::Interrupt {
                request: &HECATE_REQUEST,
                decode: decode_hecate,
                timeout: HECATE_TIMEOUT,
                max_reports: 8,
            },
        }),
        Box::new(IpiQiPro),
        Box::new(HyperXStingerCore),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 生成一个带前导零的定长回包，写入前缀与指定索引。
    fn frame_with(len: usize, prefix: &[(usize, u8)]) -> Vec<u8> {
        let mut f = vec![0u8; len];
        for &(i, b) in prefix {
            f[i] = b;
        }
        f
    }

    #[test]
    fn l8_max_records() {
        let mut reply = vec![0u8; 64];
        reply[..6].copy_from_slice(&[0xa1, 0x02, 0x04, 0x01, 0x00, 0x38]);
        // payload: ID 记录 + ASCII 序列号 + 电量记录。
        reply[6..12].copy_from_slice(&[0x02, 0x11, 0x43, 0x00, 0x9b, 0x36]);
        reply[12..14].copy_from_slice(&[0x02, 0x13]);
        reply[14..19].copy_from_slice(b"L8MAX");
        reply[19] = 0;
        reply[20..22].copy_from_slice(&[0x02, 0x25]);
        reply[22] = 90;
        assert_eq!(decode_l8_max(&reply), Some((Some(90), None)));
        // 错误头 + 超范围电量都要丢弃。
        reply[5] = 0x39;
        assert_eq!(decode_l8_max(&reply), None);
        reply[5] = 0x38;
        reply[22] = 101;
        assert_eq!(decode_l8_max(&reply), None);
    }

    #[test]
    fn ipi_qi_pro_online() {
        let mut reply = frame_with(17, &[(0, 0x08), (1, 0x03), (2, 0x00), (5, 1), (6, 1)]);
        reply[16] = compx_checksum(&reply[..16]);
        assert_eq!(decode_ipi_online(&reply), Some(true));
        reply[6] = 0;
        reply[16] = compx_checksum(&reply[..16]);
        assert_eq!(decode_ipi_online(&reply), Some(false));
        // 校验错误 / 全零无有效载荷都要丢弃。
        reply[16] ^= 0xff;
        assert_eq!(decode_ipi_online(&reply), None);
        let blank = compx_make_request();
        assert_eq!(decode_ipi_online(&blank), None);
    }

    #[test]
    fn compx_power() {
        let mut reply = frame_with(17, &[(0, 0x08), (1, 0x04), (2, 0x00), (6, 50), (7, 1)]);
        reply[16] = compx_checksum(&reply[..16]);
        assert_eq!(decode_compx_power(&reply), Some((Some(50), Some(true))));
        reply[7] = 2;
        reply[16] = compx_checksum(&reply[..16]);
        assert_eq!(decode_compx_power(&reply), Some((Some(50), None)));
        // 与请求相同 / 校验错误 / 电量超范围都要丢弃。
        assert_eq!(decode_compx_power(&compx_make_request()), None);
        reply[16] ^= 0xff;
        assert_eq!(decode_compx_power(&reply), None);
    }

    #[test]
    fn apex5_tiers() {
        let mut reply = frame_with(
            32,
            &[(0, 0x04), (1, 0x5a), (2, 0xa5), (3, 0x01), (4, 0x01), (5, 0x00),
              (6, 128), (7, 1), (12, 0x03)],
        );
        assert_eq!(decode_apex5(&reply), Some((Some(60), Some(false))));
        reply[12] = 0x10; // charging=1, tier=0
        assert_eq!(decode_apex5(&reply), Some((None, Some(true))));
        // 非法连接变体 / 无效档位都要丢弃。
        reply[6] = 127;
        assert_eq!(decode_apex5(&reply), None);
        reply[6] = 128;
        reply[12] = 0x1f; // tier=15
        assert_eq!(decode_apex5(&reply), None);
    }

    #[test]
    fn falchion_prefixed_and_unprefixed() {
        let mut reply = frame_with(65, &[(0, 0x00), (1, 0x12), (2, 0x01), (9, 0), (11, 85)]);
        assert_eq!(decode_falchion(&reply), Some((Some(85), Some(false))));
        // 64 字节帧：Windows 剥掉前导 0 后由 decode 自行补回。
        let mut short = frame_with(64, &[(0, 0x12), (1, 0x01), (8, 1), (10, 70)]);
        assert_eq!(decode_falchion(&short), Some((Some(70), Some(true))));
        // 电量超范围 / 0% 未充电都要丢弃。
        reply[11] = 101;
        assert_eq!(decode_falchion(&reply), None);
        reply[11] = 0;
        reply[9] = 0;
        assert_eq!(decode_falchion(&reply), None);
        short[0] = 0x13;
        assert_eq!(decode_falchion(&short), None);
    }

    #[test]
    fn rog_delta_ii() {
        let mut level = frame_with(64, &[(0, 0xcc), (1, 0x12), (2, 0x07), (5, 1), (6, 77)]);
        assert_eq!(decode_delta_level(&level), Some(77));
        let mut charging = frame_with(64, &[(0, 0xcc), (1, 0x12), (2, 0x08), (5, 1)]);
        assert_eq!(decode_delta_charging(&charging), Some(true));
        // FF AA 占位 / 超范围电量 / 非法充电值都要丢弃。
        level[5..7].copy_from_slice(&[0xff, 0xaa]);
        assert_eq!(decode_delta_level(&level), None);
        level[5] = 0;
        level[6] = 101;
        assert_eq!(decode_delta_level(&level), None);
        charging[5] = 2;
        assert_eq!(decode_delta_charging(&charging), None);
    }

    #[test]
    fn rog_cetra() {
        let mut level = frame_with(64, &[(0, 0xcc), (1, 0x12), (2, 0x07), (5, 0), (6, 80), (7, 60)]);
        assert_eq!(decode_cetra_level(&level), Some(60));
        let mut charging = frame_with(64, &[(0, 0xcc), (1, 0x12), (2, 0x08), (5, 1)]);
        assert_eq!(decode_cetra_charging(&charging), Some(true));
        // FF AA 占位 / 双耳均无读数 / 0xFF 充电值都要丢弃。
        level[5..7].copy_from_slice(&[0xff, 0xaa]);
        assert_eq!(decode_cetra_level(&level), None);
        level[5] = 0;
        level[6] = 101;
        level[7] = 0;
        assert_eq!(decode_cetra_level(&level), None);
        charging[5] = 0xff;
        assert_eq!(decode_cetra_charging(&charging), None);
    }

    #[test]
    fn xiaomi_mice() {
        let m4 = frame_with(32, &[(0, 0x00), (1, 0x16), (2, 0x02), (3, 0x01), (4, 65)]);
        assert_eq!(decode_xiaomi_m4(&m4), Some((Some(65), None)));
        let mut g2 = frame_with(64, &[(0, 5), (2, 1), (3, 0x16), (5, 2), (6, 88)]);
        assert_eq!(decode_xiaomi_g2(&g2), Some((Some(88), Some(true))));
        g2[5] = 1;
        assert_eq!(decode_xiaomi_g2(&g2), Some((Some(88), Some(false))));
        // 长度不符 / 电量超范围 / 非法模式都要丢弃。
        assert_eq!(decode_xiaomi_m4(&m4[..31]), None);
        let mut bad = m4.clone();
        bad[4] = 101;
        assert_eq!(decode_xiaomi_m4(&bad), None);
        g2[2] = 2;
        assert_eq!(decode_xiaomi_g2(&g2), None);
    }

    #[test]
    fn eweadn_s9_pro() {
        let mut reply = frame_with(64, &[(0, 3), (3, 20), (4, 0), (6, 0xb2)]);
        assert_eq!(decode_eweadn_s9(&reply), Some((Some(50), Some(true))));
        // 16 字节变体。
        let mut short = frame_with(16, &[(0, 3), (1, 0x50), (5, 1), (6, 40)]);
        assert_eq!(decode_eweadn_s9(&short), Some((Some(40), Some(false))));
        // 非法偏移 / 0% 未充电 / 超范围电量都要丢弃。
        reply[4] = 1;
        assert_eq!(decode_eweadn_s9(&reply), None);
        reply[4] = 0;
        reply[6] = 0x00; // 0% 且未充电：Python `(level or charging)` 为假，应丢弃。
        assert_eq!(decode_eweadn_s9(&reply), None);
        reply[6] = 0x80; // 0% 但正在充电：Python 放行。
        assert_eq!(decode_eweadn_s9(&reply), Some((Some(0), Some(true))));
        short[1] = 0x51;
        assert_eq!(decode_eweadn_s9(&short), None);
    }

    #[test]
    fn atk_n9_and_nano_m() {
        let mut n9 = frame_with(64, &[(0, 0x55), (1, 0x65), (2, 66), (3, 3)]);
        assert_eq!(decode_atk_n9(&n9), Some((Some(66), Some(true))));
        n9[3] = 2;
        assert_eq!(decode_atk_n9(&n9), Some((Some(66), Some(false))));
        // 非法状态 / 超范围电量 / 长度过短都要丢弃。
        n9[3] = 5;
        assert_eq!(decode_atk_n9(&n9), None);
        n9[3] = 3;
        n9[2] = 101;
        assert_eq!(decode_atk_n9(&n9), None);
        assert_eq!(decode_atk_n9(&[0x55, 0x65, 50, 3]), None);
    }

    #[test]
    fn aula_and_hecate() {
        let mut aula = frame_with(32, &[(0, 0x55), (1, 0x10), (2, 0x18), (3, 0), (25, 72)]);
        assert_eq!(decode_aula(&aula), Some((Some(72), None)));
        let mut hecate = frame_with(64, &[(0, 4), (3, 0x1a), (7, 0x10), (8, 55)]);
        assert_eq!(decode_hecate(&hecate), Some((Some(55), None)));
        // 错误状态页 / 非法电量 / 超范围电量都要丢弃。
        aula[3] = 1;
        assert_eq!(decode_aula(&aula), None);
        aula[3] = 0;
        aula[25] = 101;
        assert_eq!(decode_aula(&aula), None);
        hecate[7] = 0xfe;
        assert_eq!(decode_hecate(&hecate), None);
        hecate[7] = 0;
        hecate[8] = 101;
        assert_eq!(decode_hecate(&hecate), None);
    }

    #[test]
    fn stinger_connection_and_battery() {
        let mut conn = frame_with(32, &[(0, 0xff), (1, 0x30), (11, 1)]);
        assert_eq!(decode_stinger_connection(&conn), Some(true));
        conn[11] = 0;
        assert_eq!(decode_stinger_connection(&conn), Some(false));
        // 已知握手回显 / 占位值 / 未知充电位都要丢弃。
        let mut echo_padded = vec![0u8; 32];
        echo_padded[..20].copy_from_slice(&STINGER_CONNECTION);
        assert_eq!(decode_stinger_connection(&echo_padded), None);
        conn[1..3].copy_from_slice(&[0x01, 0x00]);
        assert_eq!(decode_stinger_connection(&conn), None);

        // state=5 充电：3900mV 落在充电曲线 tier 2 区间。
        let mut battery = frame_with(32, &[
            (0, 0xff), (1, 0x12), (2, 0x05), (9, 5), (11, 0x3c), (12, 0x0f),
        ]);
        assert_eq!(decode_stinger_battery(&battery), Some((Some(26), Some(true))));
        battery[9] = 6;
        assert_eq!(decode_stinger_battery(&battery), Some((Some(100), Some(false))));
        // 非法状态 / 电压越界都要丢弃。
        battery[9] = 4;
        assert_eq!(decode_stinger_battery(&battery), None);
        battery[9] = 5;
        battery[11..13].copy_from_slice(&(2400u16).to_le_bytes());
        assert_eq!(decode_stinger_battery(&battery), None);
    }
}
