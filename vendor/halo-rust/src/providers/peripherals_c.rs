//! 外设电量协议组 C：从上游 halo-battery v1.19.7 的
//! `vendor/halo-battery/feedback_receivers.py` 逐字翻译，stdin/stdout JSON 协议保持不变。
//!
//! 移植的 Python provider：
//!   VgnDragonfly3ProProvider / VgnDragonfly3SeProvider / VgnDragonfly3TurboPlusProvider /
//!   VgnF1V5TurboPlusProvider / VgnF2TurboPlusProvider / VgnS99Provider /
//!   VgnV87ProV2Provider / VgnV98ProV4Provider（含 Alternate / Timi 两个变体）/
//!   EweadnX87V2Provider / EweadnX87V2OneKProvider /
//!   ZornherZh980Provider / DareuEk87ProProvider
//!
//! EweadnS9ProProvider 已由 peripherals_a.rs 实现，故跳过（避免重复注册）。
//!
//! 协议出处见各 spec 的注释；Python 的 report_proof 机制不在本组件实现范围内，
//! 对应的设备识别能力改用 vid/pid/usage_page/usage/interface/product_string/报告长度
//! 做等价判断。Python 的 time.sleep 重试在此统一翻译成 deadline 循环。
//!
//! 注意：VgnS99Provider 与 `vgn.rs` 的 WeishengKeyboard 共享 320F:5088 / FF1C:0092 /
//! 0x1A 06 查询；本实现通过 product_string "vgn s99 2.4g dongle" 精确限定。

use crate::hid::Collection;
use crate::protocol::parse_instance_vid_pid;
use crate::providers::{Provider, Status};
use std::time::{Duration, Instant};

const SHORT_TIMEOUT: Duration = Duration::from_millis(300);
const BYTECH_TIMEOUT: Duration = Duration::from_millis(1000);
const HUAFENDA_TIMEOUT: Duration = Duration::from_millis(500);

/// (level, charging)：charging 为 None 对应 Python 的 `charging is None`
/// （DeviceStatus.charging_known 为 false）。
type Sample = (Option<u8>, Option<bool>);

// ---- 通用工具 ----

const fn frame<const N: usize>(prefix: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    let mut i = 0;
    while i < prefix.len() && i < N {
        out[i] = prefix[i];
        i += 1;
    }
    out
}

fn status(key: &str, name: &str, kind: &str, source: &str, sample: Sample) -> Status {
    let (level, charging) = sample;
    let mut st = Status::new(key, name);
    st.kind = kind.into();
    st.source = source.into();
    st.level = level;
    st.charging = charging;
    st.charging_known = charging.is_some();
    st
}

/// 与 Python `_VerifiedReceiverProvider.matches` / `identity_string` 等价的集合匹配。
/// `page == 0` / `usage == 0xffff` 表示任意；`product` 为 Some 时按
/// `(product_string or "").strip().casefold() == expected` 精确判断（这些串均为 ASCII）。
fn match_col(
    instance: &str,
    col: &Collection,
    vids: &[u16],
    pids: &[u16],
    page: u16,
    usage: u16,
    iface: Option<u8>,
    product: Option<&str>,
) -> bool {
    let Some((vid, pid)) = parse_instance_vid_pid(instance) else {
        return false;
    };
    if !vids.contains(&vid) || !pids.contains(&pid) || col.vid != vid || col.pid != pid {
        return false;
    }
    if page != 0 && col.usage_page != page {
        return false;
    }
    if usage != 0xffff && col.usage != usage {
        return false;
    }
    if !iface.is_none_or(|i| col.interface == Some(i)) {
        return false;
    }
    product.is_none_or(|p| col.product.trim().eq_ignore_ascii_case(p))
}

/// Python hidapi 对「无编号输入报告」会去掉 Windows 加的首字节 0；Rust 直接 ReadFile
/// 拿到的是原始报告，因此在 decode 前等价地剥掉这个前导零。
fn strip_unumbered(reply: &[u8]) -> &[u8] {
    if reply.len() == 65 && reply[0] == 0 {
        &reply[1..]
    } else {
        reply
    }
}

/// Python `_read_interrupt_battery` 的 write + deadline 循环读（不做 drain，
/// decode 的严格校验足以过滤异步旧帧）。
fn write_read<F>(
    col: &Collection,
    request: &[u8],
    timeout: Duration,
    decode: F,
) -> Option<Sample>
where
    F: Fn(&[u8]) -> Option<Sample>,
{
    let mut handle = col.open()?;
    let deadline = Instant::now() + timeout;
    if !handle.write(request, deadline) {
        return None;
    }
    for _ in 0..8 {
        if Instant::now() >= deadline {
            return None;
        }
        let frame = handle.read(deadline)?;
        if let Some(sample) = decode(&frame) {
            return Some(sample);
        }
    }
    None
}

// ---- 请求字节（严格来自 Python 源码）----

// VgnDragonfly3ProProvider.read_battery: 00 55 30 A5 2E 2E + 59 零 = 65 字节
const DRAGONFLY3_PRO_REQUEST: [u8; 65] = frame(&[0x00, 0x55, 0x30, 0xa5, 0x2e, 0x2e]);
// VgnDragonfly3SeProvider.read_battery: 00 55 30 + 62 零 = 65 字节
const DRAGONFLY3_SE_REQUEST: [u8; 65] = frame(&[0x00, 0x55, 0x30]);
// VgnS99Provider.read_battery: 04 00 00 1A 06 + 59 零 = 64 字节
const VGN_S99_REQUEST: [u8; 64] = frame(&[0x04, 0x00, 0x00, 0x1a, 0x06]);
// VgnDragonfly3TurboPlusProvider / VgnF1V5TurboPlusProvider: B3 06 + 62 零 = 64 字节
const TURBO_PLUS_REQUEST: [u8; 64] = frame(&[0xb3, 0x06]);
// DareuEk87ProProvider.read_battery: 00 10 03 07 80 + 60 零 = 65 字节（feature report）
const DAREU_REQUEST: [u8; 65] = frame(&[0x00, 0x10, 0x03, 0x07, 0x80]);

// ---- 解析函数（逐字照搬 Python 的索引与校验）----

/// `_decode_dragonfly_3_pro`：len==64，前缀 AA 30 A5 2E，
/// 1 <= reply[8] <= 100 且 reply[9] == 0，返回 (reply[8], False)。
fn decode_dragonfly3_pro(reply: &[u8]) -> Option<Sample> {
    let r = strip_unumbered(reply);
    if r.len() == 64
        && r.starts_with(&[0xaa, 0x30, 0xa5, 0x2e])
        && (1..=100).contains(&r[8])
        && r[9] == 0
    {
        Some((Some(r[8]), Some(false)))
    } else {
        None
    }
}

/// `_decode_dragonfly_3_se`：len==64，前缀 AA 30，reply[9] != 1，
/// reply[8] <= 100，返回 (reply[8], None)。
fn decode_dragonfly3_se(reply: &[u8]) -> Option<Sample> {
    let r = strip_unumbered(reply);
    if r.len() == 64 && r.starts_with(&[0xaa, 0x30]) && r[9] != 1 && r[8] <= 100 {
        Some((Some(r[8]), None))
    } else {
        None
    }
}

/// VgnS99Provider.read_battery 内联 decode：len==64，前缀 04 00 00 1A 06，
/// 1 <= reply[8] <= 100，返回 (reply[8], None)。
fn decode_vgn_s99(reply: &[u8]) -> Option<Sample> {
    if reply.len() == 64
        && reply.starts_with(&[0x04, 0x00, 0x00, 0x1a, 0x06])
        && (1..=100).contains(&reply[8])
    {
        Some((Some(reply[8]), None))
    } else {
        None
    }
}

/// VgnDragonfly3TurboPlusProvider 内联 decode：len==64，前缀 B4 06，
/// 0 < (reply[20] & 0x7F) <= 100，返回 (reply[20] & 0x7F, None)。
fn decode_turbo_plus(reply: &[u8]) -> Option<Sample> {
    let r = strip_unumbered(reply);
    if r.len() == 64 && r.starts_with(&[0xb4, 0x06]) && (1..=100).contains(&(r[20] & 0x7f)) {
        Some((Some(r[20] & 0x7f), None))
    } else {
        None
    }
}

/// VgnF2TurboPlusProvider：body = (8, command) + 14 零 = 16 字节，
/// request = body + (0x55 - sum(body),) = 17 字节。
fn f2_request(command: u8) -> [u8; 17] {
    let mut body = [0u8; 16];
    body[0] = 8;
    body[1] = command;
    let sum = body.iter().fold(0u8, |a, &b| a.wrapping_add(b));
    let mut request = [0u8; 17];
    request[..16].copy_from_slice(&body);
    request[16] = 0x55u8.wrapping_sub(sum);
    request
}

/// VgnF2TurboPlusProvider 内联 decode：len==17，reply[:4] == (8, command, 0, 0)，
/// reply != request，返回 (reply[6], reply[7])。
fn f2_parse(reply: &[u8], command: u8, request: &[u8]) -> Option<(u8, u8)> {
    if reply.len() == 17
        && reply[..4] == [8, command, 0, 0]
        && reply != request
    {
        Some((reply[6], reply[7]))
    } else {
        None
    }
}

/// DareuEk87ProProvider.read_battery：len==65，
/// 前缀 00 12 03 07 80 00 00，reply[8] <= 100，reply[9] == 100，
/// 标志 0 表示未充电，其他标志保留未知。
fn decode_dareu(reply: &[u8]) -> Option<Sample> {
    if reply.len() == 65
        && reply.starts_with(&[0x00, 0x12, 0x03, 0x07, 0x80, 0x00, 0x00])
        && reply[8] <= 100
        && reply[9] == 100
    {
        let charging = if reply[7] == 0 { Some(false) } else { None };
        Some((Some(reply[8]), charging))
    } else {
        None
    }
}

// ---- _VgnBytechKeyboardProvider（V87 Pro V2 / V98 Pro V4 系列）----

/// report_id 的探测方式，与 win_hid.py 的 vgn_v87_pro_v2_report_id /
/// vgn_v98_pro_v4_report_id 对应。
#[derive(Clone, Copy)]
enum ReportIdMode {
    /// V87 Pro V2：range(1,256) 中唯一同时具备 input/output report 的 id。
    Pair,
    /// V98 Pro V4：range(1,256) 中唯一具备 output report 的 id，且具备 input report。
    Output,
}

fn probe_report_id(col: &Collection, mode: ReportIdMode) -> Option<u8> {
    let mut found = None;
    for id in 1u8..=255 {
        let ok = match mode {
            ReportIdMode::Pair => col.supports_report(id, true) && col.supports_report(id, false),
            ReportIdMode::Output => col.supports_report(id, true),
        };
        if ok {
            if found.is_some() {
                return None; // 不唯一，按源码放弃
            }
            found = Some(id);
        }
    }
    let id = found?;
    if matches!(mode, ReportIdMode::Output) && !col.supports_report(id, false) {
        return None;
    }
    Some(id)
}

/// bytes((report_id, 0x87, 0, 0, 1)).ljust(63, 0) + ((255 - sum) & 0xFF)。
fn bytech_request(report_id: u8) -> [u8; 64] {
    let mut request = [0u8; 64];
    request[..5].copy_from_slice(&[report_id, 0x87, 0, 0, 1]);
    let sum = request[..63].iter().fold(0u8, |a, &b| a.wrapping_add(b));
    request[63] = 255u8.wrapping_sub(sum);
    request
}

/// len==64，reply[:3] == request[:3]，reply[4:6] == 01 00，
/// 2 <= reply[6] <= 56，1 <= reply[7] <= 100；
/// level = reply[7]，report_charging 时 charging = reply[8] & 0xF0 != 0。
fn bytech_parse(reply: &[u8], request: &[u8], report_charging: bool) -> Option<Sample> {
    if reply.len() == 64
        && reply[..3] == request[..3]
        && reply[4..6] == [0x01, 0x00]
        && (2..=56).contains(&reply[6])
        && (1..=100).contains(&reply[7])
    {
        let charging = if report_charging {
            Some(reply[8] & 0xf0 != 0)
        } else {
            None
        };
        Some((Some(reply[7]), charging))
    } else {
        None
    }
}

// ---- _HuafendaDeviceInfoProvider（EweadnX87V2 / OneK / ZornherZh980）----

#[derive(Clone, Copy)]
enum HuafendaModel {
    X87V2,
    X87V2OneK,
    Zh980,
}

/// bytes((0, 0xAA, 0x10, chunk, 0, 0, 0, int(chunk == info_size))).ljust(size, 0)。
fn huafenda_request(size: usize, info_size: usize) -> [u8; 65] {
    let chunk = info_size.min(size - 9);
    let mut request = [0u8; 65];
    request[..8].copy_from_slice(&[
        0,
        0xaa,
        0x10,
        chunk as u8,
        0,
        0,
        0,
        u8::from(chunk == info_size),
    ]);
    request
}

/// `device_info(reply[8:], row)` 及 is_model 判定，逐字翻译。
fn huafenda_device_info(
    info: &[u8],
    model: HuafendaModel,
    product: &str,
) -> Option<Sample> {
    match model {
        HuafendaModel::X87V2 | HuafendaModel::X87V2OneK => {
            if info.len() < 19 {
                return None;
            }
            let is_model = match model {
                HuafendaModel::X87V2 => {
                    if info[12..16] == [0x03, 0x00, 0x0a, 0x00] {
                        false
                    } else {
                        product.trim().eq_ignore_ascii_case("x87 v2")
                            || info[4..8] == [0x45, 0x0c, 0xbb, 0x80]
                    }
                }
                HuafendaModel::X87V2OneK => {
                    info[14..16] == [0x7e, 0x00] || info[4..8] == [0x45, 0x0c, 0xb3, 0x80]
                }
                HuafendaModel::Zh980 => unreachable!(),
            };
            if info[16] != 2 || !is_model {
                return None;
            }
            let level = info[17];
            let charging = match info[18] {
                0 => Some(false),
                1 | 2 => Some(true),
                _ => None,
            };
            if level > 100 || (level == 0 && charging != Some(true)) {
                Some((None, None))
            } else {
                Some((Some(level), charging))
            }
        }
        HuafendaModel::Zh980 => {
            if info.len() < 16 {
                return None;
            }
            if info[12..16] == [0x0a, 0x00, 0x02, 0x00] {
                Some((None, None))
            } else {
                None
            }
        }
    }
}

/// 若 len(reply)==size 且 reply[0]==0 则去掉首字节；
/// 随后 len==size-1、前缀 55 10、19<=reply[2]<=chunk、reply[3:5]==00 00。
fn huafenda_parse(
    reply: &[u8],
    size: usize,
    chunk: usize,
    model: HuafendaModel,
    product: &str,
) -> Option<Sample> {
    let r = if reply.len() == size && reply[0] == 0 {
        &reply[1..]
    } else {
        reply
    };
    if r.len() != size - 1
        || r[..2] != [0x55, 0x10]
        || !(19..=chunk).contains(&(r[2] as usize))
        || r[3..5] != [0x00, 0x00]
    {
        return None;
    }
    huafenda_device_info(&r[8..], model, product)
}

// ==================== 简单一请求一回复的 Provider ====================

struct SimpleSpec {
    name: &'static str,
    device_name: &'static str,
    kind: &'static str,
    vids: &'static [u16],
    pids: &'static [u16],
    page: u16,
    usage: u16,
    iface: Option<u8>,
    product: Option<&'static str>,
    request: &'static [u8],
    decode: fn(&[u8]) -> Option<Sample>,
}

struct SimpleProvider(&'static SimpleSpec);

impl Provider for SimpleProvider {
    fn name(&self) -> &'static str {
        self.0.name
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        let spec = self.0;
        for col in collections {
            if !match_col(
                instance,
                col,
                spec.vids,
                spec.pids,
                spec.page,
                spec.usage,
                spec.iface,
                spec.product,
            ) {
                continue;
            }
            if let Some(sample) = write_read(col, spec.request, SHORT_TIMEOUT, spec.decode) {
                return vec![status(
                    spec.name,
                    spec.device_name,
                    spec.kind,
                    spec.name,
                    sample,
                )];
            }
        }
        Vec::new()
    }
}

static SIMPLE_SPECS: &[SimpleSpec] = &[
    // VgnDragonfly3ProProvider：receiver 391D:1A03，usage FF01:0010，iface 2。
    // manufacturer_string "yjx-chip" 在本组件无对应字段（Collection 只有 product），
    // 故仅用 vid/pid/usage/iface 精确匹配。
    SimpleSpec {
        name: "vgn_dragonfly_3_pro",
        device_name: "VGN 蜻蜓 3 Pro",
        kind: "mouse",
        vids: &[0x391d],
        pids: &[0x1a03],
        page: 0xff01,
        usage: 0x0010,
        iface: Some(2),
        product: None,
        request: &DRAGONFLY3_PRO_REQUEST,
        decode: decode_dragonfly3_pro,
    },
    // VgnDragonfly3SeProvider：receiver 391D:1A01，usage FF01:0010，iface 2。
    SimpleSpec {
        name: "vgn_dragonfly_3_se",
        device_name: "VGN 蜻蜓 3 SE",
        kind: "mouse",
        vids: &[0x391d],
        pids: &[0x1a01],
        page: 0xff01,
        usage: 0x0010,
        iface: Some(2),
        product: None,
        request: &DRAGONFLY3_SE_REQUEST,
        decode: decode_dragonfly3_se,
    },
    // VgnS99Provider：receiver 320F:5088，usage FF1C:0092，
    // identity_string product_string "vgn s99 2.4g dongle"。
    SimpleSpec {
        name: "vgn_s99",
        device_name: "VGN S99",
        kind: "keyboard",
        vids: &[0x320f],
        pids: &[0x5088],
        page: 0xff1c,
        usage: 0x0092,
        iface: None,
        product: Some("vgn s99 2.4g dongle"),
        request: &VGN_S99_REQUEST,
        decode: decode_vgn_s99,
    },
    // VgnDragonfly3TurboPlusProvider：receiver 391D:1A21，usage FFC1:1，iface 1。
    SimpleSpec {
        name: "vgn_dragonfly3_turbo_plus",
        device_name: "VGN 蜻蜓 3 Turbo+",
        kind: "mouse",
        vids: &[0x391d],
        pids: &[0x1a21],
        page: 0xffc1,
        usage: 1,
        iface: Some(1),
        product: None,
        request: &TURBO_PLUS_REQUEST,
        decode: decode_turbo_plus,
    },
    // VgnF1V5TurboPlusProvider：继承 Turbo+ 的 usage/iface/协议，仅 PID 不同。
    SimpleSpec {
        name: "vgn_f1_v5_turbo_plus",
        device_name: "VGN 蜻蜓 F1 V5 Turbo+",
        kind: "mouse",
        vids: &[0x391d],
        pids: &[0x1a23],
        page: 0xffc1,
        usage: 1,
        iface: Some(1),
        product: None,
        request: &TURBO_PLUS_REQUEST,
        decode: decode_turbo_plus,
    },
];

// ==================== VgnF2TurboPlusProvider（两步握手）====================

struct F2Provider;

impl Provider for F2Provider {
    fn name(&self) -> &'static str {
        "vgn_f2_turbo_plus"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        let Some((vid, pid)) = parse_instance_vid_pid(instance) else {
            return Vec::new();
        };
        if vid != 0x391d || pid != 0x1a31 {
            return Vec::new();
        }
        for col in collections {
            if !match_col(
                instance,
                col,
                &[0x391d],
                &[0x1a31],
                0xff02,
                2,
                Some(1),
                None,
            ) {
                continue;
            }
            let Some(mut handle) = col.open() else { continue };

            // 第一步：command 3 查在线标记，要求 reply[6] == 1。
            let req_online = f2_request(3);
            let deadline = Instant::now() + SHORT_TIMEOUT;
            if !handle.write(&req_online, deadline) {
                continue;
            }
            let mut online = false;
            for _ in 0..8 {
                if Instant::now() >= deadline {
                    break;
                }
                let Some(frame) = handle.read(deadline) else { break };
                if let Some((state, _)) = f2_parse(&frame, 3, &req_online) {
                    online = state == 1;
                    break;
                }
            }
            if !online {
                continue;
            }

            // 第二步：command 4 读电量，req[6] > 100 时整轮放弃。
            let req_battery = f2_request(4);
            let deadline = Instant::now() + SHORT_TIMEOUT;
            if !handle.write(&req_battery, deadline) {
                continue;
            }
            for _ in 0..8 {
                if Instant::now() >= deadline {
                    break;
                }
                let Some(frame) = handle.read(deadline) else { break };
                if let Some((level, flag)) = f2_parse(&frame, 4, &req_battery) {
                    if level > 100 {
                        return Vec::new();
                    }
                    let charging = match flag {
                        0 => Some(false),
                        1 => Some(true),
                        _ => None,
                    };
                    return vec![status(
                        "vgn_f2_turbo_plus",
                        "VGN 蜻蜓 F2 Turbo+",
                        "mouse",
                        "vgn_f2_turbo_plus",
                        (Some(level), charging),
                    )];
                }
            }
        }
        Vec::new()
    }
}

// ==================== _VgnBytechKeyboardProvider 系列 ====================

struct BytechSpec {
    name: &'static str,
    device_name: &'static str,
    vids: &'static [u16],
    pids: &'static [u16],
    iface: Option<u8>,
    product: Option<&'static str>,
    report_charging: bool,
    mode: ReportIdMode,
}

struct BytechProvider(&'static BytechSpec);

impl Provider for BytechProvider {
    fn name(&self) -> &'static str {
        self.0.name
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        let spec = self.0;
        let Some((vid, _)) = parse_instance_vid_pid(instance) else {
            return Vec::new();
        };
        if !spec.vids.contains(&vid) {
            return Vec::new();
        }
        for col in collections {
            if !match_col(
                instance,
                col,
                spec.vids,
                spec.pids,
                0xff60,
                0x0061,
                spec.iface,
                spec.product,
            ) {
                continue;
            }
            // Python 的 report_id 来自 HID 描述符探测，Rust 侧用 supports_report 等价探测。
            let Some(report_id) = probe_report_id(col, spec.mode) else {
                continue;
            };
            let request = bytech_request(report_id);
            let deadline = Instant::now() + BYTECH_TIMEOUT;
            let Some(mut handle) = col.open() else { continue };
            if !handle.write(&request, deadline) {
                continue;
            }
            // drain_reports=4/64 对应允许跳过更多异步帧，deadline 循环最多读 64 帧。
            for _ in 0..64 {
                if Instant::now() >= deadline {
                    break;
                }
                let Some(frame) = handle.read(deadline) else { break };
                if let Some(sample) = bytech_parse(&frame, &request, spec.report_charging) {
                    return vec![status(
                        spec.name,
                        spec.device_name,
                        "keyboard",
                        spec.name,
                        sample,
                    )];
                }
            }
        }
        Vec::new()
    }
}

static BYTECH_SPECS: &[BytechSpec] = &[
    // VgnV87ProV2Provider：receiver 391D:2A06，usage FF60:0061，iface 3，
    // product_string "vgn v87pro v2 2.4g dongle"，report_charging=True。
    BytechSpec {
        name: "vgn_v87_pro_v2",
        device_name: "VGN V87 Pro V2",
        vids: &[0x391d],
        pids: &[0x2a06],
        iface: Some(3),
        product: Some("vgn v87pro v2 2.4g dongle"),
        report_charging: true,
        mode: ReportIdMode::Pair,
    },
    // VgnV98ProV4Provider：receiver 391D:2A03，usage FF60:0061，
    // report_charging=False，drain_reports=64。
    BytechSpec {
        name: "vgn_v98_pro_v4",
        device_name: "VGN V98 Pro V4",
        vids: &[0x391d],
        pids: &[0x2a03],
        iface: None,
        product: None,
        report_charging: false,
        mode: ReportIdMode::Output,
    },
    // VgnV98ProV4AlternateProvider：receiver 391D:2A04。
    BytechSpec {
        name: "vgn_v98_pro_v4_alt",
        device_name: "VGN V98 Pro V4",
        vids: &[0x391d],
        pids: &[0x2a04],
        iface: None,
        product: None,
        report_charging: false,
        mode: ReportIdMode::Output,
    },
    // VgnV98ProV4TimiProvider：receiver 391D:2A0A。
    BytechSpec {
        name: "vgn_v98_pro_v4_timi",
        device_name: "VGN V98 Pro V4 TIMI",
        vids: &[0x391d],
        pids: &[0x2a0a],
        iface: None,
        product: None,
        report_charging: false,
        mode: ReportIdMode::Output,
    },
];

// ==================== _HuafendaDeviceInfoProvider 系列 ====================

struct HuafendaSpec {
    name: &'static str,
    device_name: &'static str,
    vids: &'static [u16],
    pids: &'static [u16],
    product_strings: &'static [&'static str],
    info_size: usize,
    model: HuafendaModel,
}

struct HuafendaProvider(&'static HuafendaSpec);

impl Provider for HuafendaProvider {
    fn name(&self) -> &'static str {
        self.0.name
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        let spec = self.0;
        for col in collections {
            if !match_col(
                instance,
                col,
                spec.vids,
                spec.pids,
                0xff60,
                0x0061,
                None,
                None,
            ) {
                continue;
            }
            // matches: product.strip().casefold() in product_strings
            let product = col.product.trim().to_ascii_lowercase();
            if !spec.product_strings.iter().any(|s| product == *s) {
                continue;
            }
            // size = caps["output"]，必须是 33 或 65，且 caps["input"] == size。
            if !(col.output_len == 33 || col.output_len == 65) || col.input_len != col.output_len {
                continue;
            }
            let size = col.output_len;
            let chunk = spec.info_size.min(size - 9);
            let request = huafenda_request(size, spec.info_size);
            let sample = write_read(col, &request[..size], HUAFENDA_TIMEOUT, |reply| {
                huafenda_parse(reply, size, chunk, spec.model, &col.product)
            });
            if let Some(sample) = sample {
                return vec![status(
                    spec.name,
                    spec.device_name,
                    "keyboard",
                    spec.name,
                    sample,
                )];
            }
        }
        Vec::new()
    }
}

static HUAFENDA_SPECS: &[HuafendaSpec] = &[
    // EweadnX87V2Provider：receiver 0C45:FEF9，product_strings ("2.4g dongle","x87 v2")，
    // info_size 56。
    HuafendaSpec {
        name: "eweadn_x87_v2",
        device_name: "前行者 X87 V2",
        vids: &[0x0c45],
        pids: &[0xfef9],
        product_strings: &["2.4g dongle", "x87 v2"],
        info_size: 56,
        model: HuafendaModel::X87V2,
    },
    // EweadnX87V2OneKProvider：receiver 0C45:FEFA，product_strings ("eweadn x87",)。
    HuafendaSpec {
        name: "eweadn_x87_v2_1k",
        device_name: "前行者 X87 V2 (1K)",
        vids: &[0x0c45],
        pids: &[0xfefa],
        product_strings: &["eweadn x87"],
        info_size: 56,
        model: HuafendaModel::X87V2OneK,
    },
    // ZornherZh980Provider：receiver 05AC:024F，product_strings ("2.4g dongle",)，
    // info_size 48。与 longtail.rs 的 aula_f108 共享 VID/PID/usage，靠 product 与协议区分。
    HuafendaSpec {
        name: "zornher_zh980",
        device_name: "佐赫 ZH980",
        vids: &[0x05ac],
        pids: &[0x024f],
        product_strings: &["2.4g dongle"],
        info_size: 48,
        model: HuafendaModel::Zh980,
    },
];

// ==================== Feature report Provider（EweadnS9Pro / DareuEk87Pro）====================

struct FeatureSpec {
    name: &'static str,
    device_name: &'static str,
    kind: &'static str,
    vids: &'static [u16],
    pids: &'static [u16],
    page: u16,
    usage: u16,
    iface: Option<u8>,
    product: Option<&'static str>,
    request: &'static [u8],
    feature_len: usize,
    report_id: u8,
    retries: usize,
    decode: fn(&[u8]) -> Option<Sample>,
}

struct FeatureProvider(&'static FeatureSpec);

impl Provider for FeatureProvider {
    fn name(&self) -> &'static str {
        self.0.name
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        let spec = self.0;
        let Some((vid, pid)) = parse_instance_vid_pid(instance) else {
            return Vec::new();
        };
        if !spec.vids.contains(&vid) || !spec.pids.contains(&pid) {
            return Vec::new();
        }
        for col in collections {
            if !match_col(
                instance,
                col,
                spec.vids,
                spec.pids,
                spec.page,
                spec.usage,
                spec.iface,
                spec.product,
            ) {
                continue;
            }
            if col.feature_len != spec.feature_len {
                continue;
            }
            let Some(mut handle) = col.open() else { continue };
            for _ in 0..spec.retries {
                let deadline = Instant::now() + SHORT_TIMEOUT;
                if !handle.set_feature(spec.request, deadline) {
                    continue;
                }
                let Some(reply) = handle.get_feature(spec.report_id, deadline) else {
                    continue;
                };
                if let Some(sample) = (spec.decode)(&reply) {
                    return vec![status(
                        spec.name,
                        spec.device_name,
                        spec.kind,
                        spec.name,
                        sample,
                    )];
                }
            }
        }
        Vec::new()
    }
}

static FEATURE_SPECS: &[FeatureSpec] = &[
    // DareuEk87ProProvider：receiver 260D:0037，usage 000C:1，iface 3，
    // product_string "usb 2.4g receiver"，report_lengths (0,0,65)，
    // feature report id 0，源码循环 3 次。
    FeatureSpec {
        name: "dareu_ek87_pro",
        device_name: "达尔优 EK87 Pro",
        kind: "keyboard",
        vids: &[0x260d],
        pids: &[0x0037],
        page: 0x000c,
        usage: 1,
        iface: Some(3),
        product: Some("usb 2.4g receiver"),
        request: &DAREU_REQUEST,
        feature_len: 65,
        report_id: 0,
        retries: 3,
        decode: decode_dareu,
    },
];

pub fn all_providers() -> Vec<Box<dyn Provider>> {
    let mut all: Vec<Box<dyn Provider>> = Vec::new();
    all.extend(
        SIMPLE_SPECS
            .iter()
            .map(|s| Box::new(SimpleProvider(s)) as Box<dyn Provider>),
    );
    all.push(Box::new(F2Provider));
    all.extend(
        BYTECH_SPECS
            .iter()
            .map(|s| Box::new(BytechProvider(s)) as Box<dyn Provider>),
    );
    all.extend(
        HUAFENDA_SPECS
            .iter()
            .map(|s| Box::new(HuafendaProvider(s)) as Box<dyn Provider>),
    );
    all.extend(
        FEATURE_SPECS
            .iter()
            .map(|s| Box::new(FeatureProvider(s)) as Box<dyn Provider>),
    );
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(prefix: &[u8], len: usize) -> Vec<u8> {
        let mut f = vec![0u8; len];
        f[..prefix.len()].copy_from_slice(prefix);
        f
    }

    #[test]
    fn dragonfly3_pro_parser() {
        // 合法：74% 回包（Python 实测），Rust 侧带 Windows 前导零。
        // Python reply（64 字节）前缀 AA 30 A5 2E、电量 [8]=74、充电 [9]=0；
        // Rust 原始报告前面多一个 0，故整体后移 1 字节。
        let mut raw = vec![0u8; 65];
        raw[1..5].copy_from_slice(&[0xaa, 0x30, 0xa5, 0x2e]);
        raw[9] = 74; // strip 后 reply[8]
        raw[10] = 0; // strip 后 reply[9]
        assert_eq!(decode_dragonfly3_pro(&raw), Some((Some(74), Some(false))));
        // 已去掉前导零的形态也必须接受。
        let stripped = &raw[1..];
        assert_eq!(decode_dragonfly3_pro(stripped), Some((Some(74), Some(false))));
        // 非法：充电标志非 0、电量为 0、前缀错、长度错。
        raw[10] = 1;
        assert_eq!(decode_dragonfly3_pro(&raw), None);
        raw[10] = 0;
        raw[9] = 0;
        assert_eq!(decode_dragonfly3_pro(&raw), None);
        raw[9] = 74;
        raw[2] = 0x2f; // 破坏 strip 后的前缀
        assert_eq!(decode_dragonfly3_pro(&raw), None);
        assert_eq!(decode_dragonfly3_pro(&[0u8; 32]), None);
    }

    #[test]
    fn dragonfly3_se_parser() {
        let mut raw = vec![0u8; 65];
        raw[1..3].copy_from_slice(&[0xaa, 0x30]);
        raw[9] = 86; // strip 后 reply[8]
        raw[10] = 0; // strip 后 reply[9]，0 表示无线
        assert_eq!(decode_dragonfly3_se(&raw), Some((Some(86), None)));
        // reply[8] == 0 允许（无线 0%）；reply[9] == 1 表示有线，拒绝。
        raw[9] = 0;
        assert_eq!(decode_dragonfly3_se(&raw), Some((Some(0), None)));
        raw[10] = 1;
        assert_eq!(decode_dragonfly3_se(&raw), None);
        raw[10] = 0;
        raw[9] = 101;
        assert_eq!(decode_dragonfly3_se(&raw), None);
    }

    #[test]
    fn vgn_s99_parser() {
        let mut f = fill(&[0x04, 0x00, 0x00, 0x1a, 0x06], 64);
        f[8] = 100;
        assert_eq!(decode_vgn_s99(&f), Some((Some(100), None)));
        f[8] = 0;
        assert_eq!(decode_vgn_s99(&f), None);
        f[8] = 55;
        f[3] = 0x1b;
        assert_eq!(decode_vgn_s99(&f), None);
        assert_eq!(decode_vgn_s99(&VGN_S99_REQUEST), None);
    }

    #[test]
    fn turbo_plus_parser() {
        let mut f = fill(&[0xb4, 0x06], 64);
        f[20] = 0x80 | 76; // bit7 忽略
        assert_eq!(decode_turbo_plus(&f), Some((Some(76), None)));
        f[20] = 0;
        assert_eq!(decode_turbo_plus(&f), None); // 0 < level
        f[20] = 101;
        assert_eq!(decode_turbo_plus(&f), None);
        f[20] = 50;
        f[1] = 0x07;
        assert_eq!(decode_turbo_plus(&f), None);
        assert_eq!(decode_turbo_plus(&TURBO_PLUS_REQUEST), None);
    }

    #[test]
    fn f2_parser() {
        let online = f2_request(3);
        assert_eq!(online[0], 8);
        assert_eq!(online[1], 3);
        assert_eq!(online[16], 0x55u8.wrapping_sub(11));
        let mut reply = online;
        reply[6] = 1;
        reply[7] = 0;
        assert_eq!(f2_parse(&reply, 3, &online), Some((1, 0)));
        // 与请求完全相同（未更新的回显）必须拒绝。
        assert_eq!(f2_parse(&online, 3, &online), None);
        // 命令号不匹配 / 长度错。
        assert_eq!(f2_parse(&reply, 4, &online), None);
        assert_eq!(f2_parse(&reply[..16], 3, &online), None);
    }

    #[test]
    fn bytech_parser() {
        let req = bytech_request(0x07);
        assert_eq!(req[0], 0x07);
        assert_eq!(req[1], 0x87);
        assert_eq!(req[4], 1);
        assert_eq!(req[63], 255u8.wrapping_sub(req[..63].iter().fold(0u8, |a, &b| a + b)));
        let mut reply = req;
        reply[4] = 1;
        reply[5] = 0;
        reply[6] = 30;
        reply[7] = 85;
        reply[8] = 0xf0;
        assert_eq!(bytech_parse(&reply, &req, true), Some((Some(85), Some(true))));
        assert_eq!(bytech_parse(&reply, &req, false), Some((Some(85), None)));
        // reply[7] 越界 / reply[:3] 不匹配 / reply[4:6] 错。
        reply[7] = 101;
        assert_eq!(bytech_parse(&reply, &req, true), None);
        reply[7] = 85;
        reply[0] = 0x08;
        assert_eq!(bytech_parse(&reply, &req, true), None);
        reply[0] = 0x07;
        reply[4] = 0;
        assert_eq!(bytech_parse(&reply, &req, true), None);
    }

    #[test]
    fn dareu_parser() {
        let mut f = fill(&[0x00, 0x12, 0x03, 0x07, 0x80, 0x00, 0x00], 65);
        f[7] = 0; // 未充电
        f[8] = 76;
        f[9] = 100;
        assert_eq!(decode_dareu(&f), Some((Some(76), Some(false))));
        f[7] = 1; // 未知标志
        assert_eq!(decode_dareu(&f), Some((Some(76), None)));
        // 非法：reply[9] != 100、电量越界、前缀错。
        f[9] = 99;
        assert_eq!(decode_dareu(&f), None);
        f[9] = 100;
        f[8] = 101;
        assert_eq!(decode_dareu(&f), None);
        f[8] = 76;
        f[1] = 0x13;
        assert_eq!(decode_dareu(&f), None);
        assert_eq!(decode_dareu(&DAREU_REQUEST), None);
    }

    #[test]
    fn huafenda_x87v2_parser() {
        // size=65, chunk=min(56,65-9)=56，请求末字节为 1。
        let req = huafenda_request(65, 56);
        assert_eq!(req[0], 0);
        assert_eq!(req[1], 0xaa);
        assert_eq!(req[2], 0x10);
        assert_eq!(req[3], 56);
        assert_eq!(req[7], 1);
        // 回包去掉前导零后 r = raw[1..]，info = r[8..] = raw[9..]：
        // r[0]=raw[1], r[2]=raw[3]，info[4:8]=raw[13..17]，
        // info[12:16]=raw[21..25]，info[16..19]=raw[25..28]。
        let mut raw = vec![0u8; 65];
        raw[1] = 0x55; // r[0]
        raw[2] = 0x10; // r[1]
        raw[3] = 56; // r[2]
        raw[13..17].copy_from_slice(&[0x45, 0x0c, 0xbb, 0x80]); // info[4:8] 型号
        raw[25] = 2; // info[16]
        raw[26] = 88; // info[17] 电量
        raw[27] = 1; // info[18] 充电
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2, "2.4g dongle"),
            Some((Some(88), Some(true)))
        );
        // info[16] != 2 → 拒绝。
        raw[25] = 3;
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2, "2.4g dongle"),
            None
        );
        raw[25] = 2;
        // info[12:16]==03 00 0A 00 → is_model 为 false，product 也无用。
        raw[21..25].copy_from_slice(&[3, 0, 10, 0]);
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2, "2.4g dongle"),
            None
        );
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2, " X87 V2 "),
            None
        );
        // 清除排除标记与型号标记后，仅 product == "x87 v2" 可放行。
        raw[21..25].fill(0);
        raw[13..17].fill(0);
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2, "2.4g dongle"),
            None
        );
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2, " X87 V2 "),
            Some((Some(88), Some(true)))
        );
    }

    #[test]
    fn huafenda_x87v2_1k_parser() {
        let mut raw = vec![0u8; 65];
        raw[1] = 0x55;
        raw[2] = 0x10;
        raw[3] = 56;
        raw[23..25].copy_from_slice(&[0x7e, 0x00]); // info[14:16] OneK 型号标记
        raw[25] = 2; // info[16]
        raw[26] = 70; // info[17]
        raw[27] = 2; // info[18] 充电
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2OneK, "eweadn x87"),
            Some((Some(70), Some(true)))
        );
        raw[23] = 0; // 主标记失效，改用 info[4:8] 备用型号标记
        raw[13..17].copy_from_slice(&[0x45, 0x0c, 0xb3, 0x80]);
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2OneK, "eweadn x87"),
            Some((Some(70), Some(true)))
        );
        raw[13] = 0;
        assert_eq!(
            huafenda_parse(&raw, 65, 56, HuafendaModel::X87V2OneK, "eweadn x87"),
            None
        );
    }

    #[test]
    fn huafenda_zh980_parser() {
        // size=65, info_size=48 → chunk=48，请求末字节为 1。
        let req = huafenda_request(65, 48);
        assert_eq!(req[3], 48);
        assert_eq!(req[7], 1);
        let mut raw = vec![0u8; 65];
        raw[1] = 0x55;
        raw[2] = 0x10;
        raw[3] = 48;
        raw[21..25].copy_from_slice(&[0x0a, 0x00, 0x02, 0x00]); // info[12:16] 排除标记
        assert_eq!(
            huafenda_parse(&raw, 65, 48, HuafendaModel::Zh980, "2.4g dongle"),
            Some((None, None))
        );
        raw[21] = 0;
        assert_eq!(
            huafenda_parse(&raw, 65, 48, HuafendaModel::Zh980, "2.4g dongle"),
            None
        );
        // 前缀错 → 拒绝。
        raw[21..25].copy_from_slice(&[0x0a, 0x00, 0x02, 0x00]);
        raw[2] = 0x11;
        assert_eq!(
            huafenda_parse(&raw, 65, 48, HuafendaModel::Zh980, "2.4g dongle"),
            None
        );
    }

    #[test]
    fn registration_and_instance_filter() {
        let providers = all_providers();
        for name in [
            "vgn_dragonfly_3_pro",
            "vgn_dragonfly_3_se",
            "vgn_dragonfly3_turbo_plus",
            "vgn_f1_v5_turbo_plus",
            "vgn_f2_turbo_plus",
            "vgn_s99",
            "vgn_v87_pro_v2",
            "vgn_v98_pro_v4",
            "vgn_v98_pro_v4_alt",
            "vgn_v98_pro_v4_timi",
            "eweadn_x87_v2",
            "eweadn_x87_v2_1k",
            "zornher_zh980",
            "dareu_ek87_pro",
        ] {
            assert!(providers.iter().any(|p| p.name() == name), "缺少 {name}");
        }
        let expected = SIMPLE_SPECS.len()
            + 1
            + BYTECH_SPECS.len()
            + HUAFENDA_SPECS.len()
            + FEATURE_SPECS.len();
        assert_eq!(providers.len(), expected);
        // 无集合 / VID/PID 不匹配时不产出，也不触碰 HID。
        let p = providers.iter().find(|p| p.name() == "vgn_dragonfly_3_pro").unwrap();
        assert!(p.poll(r"USB\VID_391D&PID_1A03\7&ABC&0&0", &[]).is_empty());
        assert!(p.poll(r"USB\VID_391D&PID_1A01\7&ABC&0&0", &[]).is_empty());
    }
}
