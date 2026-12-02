//! 移植上游 Python halo-battery v1.19.7 `feedback_receivers.py` 的外设 provider。
//!
//! 协议出处（逐字翻译，不做猜测）：
//! - `MchoseK7UltraProvider`            -> feedback_receivers.py:557，短 report 0x11 状态查询，
//!   底层 `mchose.make_request / parse_status` 取自 `providers/mchose.py`（见 mchose.rs）。
//! - `MchoseK7V2UltraPlusProvider`      -> feedback_receivers.py:743，0x3837:0x1014 的
//!   M HUB 0900 查询（`mchose.make_mc_request / parse_mc_info`），排除 A7 V3 Ultra+ 产品名。
//! - `Mchose1015KeyboardProvider`       -> feedback_receivers.py:773，0x3837:0x1015，
//!   按 models 字典的 product_string 放行，状态页需 `37 38 23 20` 且 byte 10 非零。
//! - `_SonixKeyboardStatusProvider`     -> feedback_receivers.py:798，Sonix dongle 33 字节
//!   查询；命令/解析与 `providers/attackshark_x66.py` 一致（该协议本身已在
//!   product_string.rs 的 `attackshark_x66` 实现，这里只补两个型号专用 provider）。
//!   - `AjazzAk980V2Provider`           -> feedback_receivers.py:818，0C45:FEFE，产品名前缀。
//!   - `GanssGs3104tProProvider`        -> feedback_receivers.py:835，05AC:024F，精确产品名。
//! - `AjazzAk820MaxPlusProvider`        -> feedback_receivers.py:663，被动只读 8/9 字节报告。
//! - `InphicIn9NearlinkProvider`        -> feedback_receivers.py:645，被动只读 64 字节报告。
//! - `NuphyWh80Provider`                -> feedback_receivers.py:703，0x19F5:0x8F01，
//!   先读模式再按模式偏移读电量的两步 0900 风格查询。
//!
//! Python 的 `report_proof` 验证标记在本组件中不复刻；`time.sleep` 的重试改为
//! `Instant` deadline 循环。Rust `Status` 无 approximate/ui_params 字段的协议保持默认。

use crate::hid::Collection;
use crate::protocol::parse_instance_vid_pid;
use crate::providers::mchose;
use crate::providers::{Provider, Status};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const IO_TIMEOUT: Duration = Duration::from_millis(300);
const DRAIN_TIMEOUT: Duration = Duration::from_millis(1);
const ATTEMPT_GAP: Duration = Duration::from_millis(120); // mchose.ATTEMPT_GAP
const DRAIN_REPORTS: usize = 4; // _read_interrupt_battery(drain_reports=4)
const READ_ATTEMPTS: usize = 8; // _read_interrupt_battery(max_reports=8)
const PASSIVE_READS: usize = 64; // _PassiveBatteryProvider: range(64)

// mchose.py 常量（与 mchose.rs 一致）
const CMD_STATUS: u8 = 0x06;
const SHORT_REPORT: u8 = 0x11;
const SHORT_LEN: usize = 20;

type Battery = (u8, Option<bool>);

pub fn all_providers() -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(MchoseK7Ultra),
        Box::new(MchoseK7V2UltraPlus),
        Box::new(Mchose1015Keyboard),
        Box::new(AjazzAk980V2),
        Box::new(GanssGs3104tPro),
        passive(
            "ajazz_ak820_max_plus",
            "黑爵 AK820 MAX PLUS",
            "keyboard",
            0x1a2c,
            0x8fff,
            &[8, 9],
            parse_ak820,
        ),
        passive(
            "inphic_in9_nearlink",
            "英菲克 IN9 星闪版",
            "mouse",
            0x7768,
            0x642c,
            &[64],
            parse_inphic,
        ),
        Box::new(NuphyWh80),
    ]
}

/// Python `DeviceStatus(name, device_name, level=, charging=, charging_known=...)`。
/// charging=None 时 Python 把 charging_known 置 false，引擎会忽略 charging 值。
fn status(
    key: &'static str,
    name: impl Into<String>,
    kind: &'static str,
    source: &'static str,
    level: u8,
    charging: Option<bool>,
) -> Status {
    let mut st = Status::new(key, name);
    st.kind = kind.into();
    st.source = source.into();
    st.level = Some(level);
    st.charging = charging;
    st.charging_known = charging.is_some();
    st
}

fn xor8(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |acc, &b| acc ^ b)
}

/// `_read_interrupt_battery`：先清掉排队的旧报告，写一次请求，再在 deadline 内
/// 最多读 8 帧直到 decode 接受。Python 用 `set_nonblocking(True)` 做 drain。
fn read_interrupt(
    col: &Collection,
    request: &[u8],
    decode: impl Fn(&[u8]) -> Option<Battery>,
    timeout: Duration,
) -> Option<Battery> {
    let mut handle = col.open()?;
    let mut drained_all = true;
    for _ in 0..DRAIN_REPORTS {
        if handle.read(Instant::now() + DRAIN_TIMEOUT).is_none() {
            drained_all = false;
            break;
        }
    }
    // Python 的 for...else：4 次 drain 都读到数据（队列仍是满的）则放弃本轮。
    if drained_all {
        return None;
    }
    if !handle.write(request, Instant::now() + IO_TIMEOUT) {
        return None;
    }
    let deadline = Instant::now() + timeout;
    for _ in 0..READ_ATTEMPTS {
        if Instant::now() >= deadline {
            return None;
        }
        let Some(reply) = handle.read(deadline) else {
            return None;
        };
        if let Some(sample) = decode(&reply) {
            return Some(sample);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// MchoseK7UltraProvider（0x3837:0x1001，FF01:0001，feature report）
// ---------------------------------------------------------------------------

struct MchoseK7Ultra;

impl Provider for MchoseK7Ultra {
    fn name(&self) -> &'static str {
        "mchose_k7_ultra"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        if parse_instance_vid_pid(instance) != Some((0x3837, 0x1001)) {
            return Vec::new();
        }
        for col in collections.iter().filter(|c| {
            c.vid == 0x3837
                && c.pid == 0x1001
                && c.usage_page == 0xff01
                && c.usage == 1
                && c.product.trim().to_lowercase() == "mchose k7 ultra"
        }) {
            if let Some((level, charging)) = read_k7_ultra(col) {
                return vec![status(
                    "mchose_k7_ultra",
                    "迈从 K7 Ultra",
                    "mouse",
                    "mchose_k7_ultra",
                    level,
                    charging,
                )];
            }
        }
        Vec::new()
    }
}

/// Python `MchoseK7UltraProvider.read_battery`：feature 长度 21/65，6 次尝试，
/// 连续两次相同 signature（reply[2:13]）才接纳。
fn read_k7_ultra(col: &Collection) -> Option<Battery> {
    let size = col.feature_len;
    if size != 21 && size != 65 {
        return None;
    }
    let mut request = mchose::make_request(CMD_STATUS, SHORT_REPORT, SHORT_LEN);
    request.resize(size, 0);
    let mut handle = col.open()?;
    let mut previous: Option<Vec<u8>> = None;
    for _ in 0..6 {
        if !handle.set_feature(&request, Instant::now() + IO_TIMEOUT) {
            return None;
        }
        std::thread::sleep(ATTEMPT_GAP);
        let Some(reply) = handle.get_feature(SHORT_REPORT, Instant::now() + IO_TIMEOUT) else {
            previous = None;
            continue;
        };
        let Some((level, charging, signature)) = parse_k7_ultra(&reply) else {
            previous = None;
            continue;
        };
        if previous.as_deref() == Some(signature) {
            return Some((level, charging));
        }
        previous = Some(signature.to_vec());
    }
    None
}

/// 前缀 `11 F9 C8 C7` + mchose.parse_status 且 model != 0；
/// charge 仅 0/1 有意义（等同 `charge == 1 if charge in (0, 1) else None`）。
fn parse_k7_ultra(reply: &[u8]) -> Option<(u8, Option<bool>, &[u8])> {
    if reply.len() < 13 || !reply.starts_with(&[0x11, 0xf9, 0xc8, 0xc7]) {
        return None;
    }
    let (level, charge, model, _) = mchose::parse_status(reply)?;
    if model == 0 {
        return None;
    }
    let charging = match charge {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    Some((level, charging, &reply[2..13]))
}

// ---------------------------------------------------------------------------
// MchoseK7V2UltraPlusProvider（0x3837:0x1014，FF01:0001，iface 2）
// ---------------------------------------------------------------------------

struct MchoseK7V2UltraPlus;

impl Provider for MchoseK7V2UltraPlus {
    fn name(&self) -> &'static str {
        "mchose_k7_v2_ultra_plus"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        if parse_instance_vid_pid(instance) != Some((0x3837, 0x1014)) {
            return Vec::new();
        }
        let request = mchose::make_mc_request();
        for col in collections.iter().filter(|c| {
            c.vid == 0x3837
                && c.pid == 0x1014
                && c.usage_page == 0xff01
                && c.usage == 1
                && c.interface == Some(2)
                // Python matches(): 1014 也有 A7 V3 Ultra+ 的反馈，避免误查。
                && !c.product.trim().to_lowercase().starts_with("mchose a7 ")
        }) {
            if let Some((level, charging)) = read_interrupt(
                col,
                &request,
                parse_mc_1014,
                Duration::from_millis(300),
            ) {
                return vec![status(
                    "mchose_k7_v2_ultra_plus",
                    "迈从 K7 V2 Ultra+",
                    "keyboard",
                    "mchose_k7_v2_ultra_plus",
                    level,
                    charging,
                )];
            }
        }
        Vec::new()
    }
}

fn parse_mc_1014(reply: &[u8]) -> Option<Battery> {
    mchose::parse_mc_info(reply).map(|(level, charging)| (level, Some(charging)))
}

// ---------------------------------------------------------------------------
// Mchose1015KeyboardProvider（0x3837:0x1015，FF80:0001）
// ---------------------------------------------------------------------------

struct Mchose1015Keyboard;

impl Provider for Mchose1015Keyboard {
    fn name(&self) -> &'static str {
        "mchose_1015_keyboard"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        if parse_instance_vid_pid(instance) != Some((0x3837, 0x1015)) {
            return Vec::new();
        }
        let request = mchose::make_mc_request();
        for col in collections.iter().filter(|c| {
            c.vid == 0x3837
                && c.pid == 0x1015
                && c.usage_page == 0xff80
                && c.usage == 1
                && model_1015(&c.product).is_some()
        }) {
            // Python 在 read_selected_collection 里按 product 决定 device_name。
            let Some(name) = model_1015(&col.product) else { continue };
            if let Some((level, charging)) = read_interrupt(
                col,
                &request,
                parse_1015,
                Duration::from_millis(300),
            ) {
                return vec![status(
                    "mchose_1015_keyboard",
                    name,
                    "keyboard",
                    "mchose_1015_keyboard",
                    level,
                    charging,
                )];
            }
        }
        Vec::new()
    }
}

/// Python `models` 字典的 key（strip + casefold 后精确匹配）。
fn model_1015(product: &str) -> Option<&'static str> {
    match product.trim().to_lowercase().as_str() {
        "mchose k87 v3 2.4g" => Some("迈从 K87 V3"),
        "mchose g98 v3 2.4g" => Some("迈从 G98 V3"),
        "mchose g87 v3 2.4g" => Some("迈从 G87 V3"),
        _ => None,
    }
}

/// Python `_decode_mchose_1015_keyboard`：payload 至少 20 字节、头 `37 38 23 20`、
/// byte 10 非零，再交给 mchose.parse_mc_info。
fn parse_1015(reply: &[u8]) -> Option<Battery> {
    let payload = mchose::mc_payload(reply)?;
    if payload.len() < 20
        || payload[..4] != [0x37, 0x38, 0x23, 0x20]
        || payload[10] == 0
    {
        return None;
    }
    parse_mc_1014(reply)
}

// ---------------------------------------------------------------------------
// Sonix 键盘（_SonixKeyboardStatusProvider + AjazzAk980V2 / GanssGs3104tPro）
// ---------------------------------------------------------------------------

/// attackshark_x66.py `make_request`：33 字节，00 | 20 01 | 补零 | 前 32 字节和。
fn make_x66_request() -> [u8; 33] {
    let mut frame = [0u8; 33];
    frame[1] = 0x20;
    frame[2] = 0x01;
    frame[32] = frame[..32].iter().fold(0u8, |a, &b| a.wrapping_add(b)); // 0x21
    frame
}

/// Python `_SonixKeyboardStatusProvider.read_battery.decode`：
/// 33 字节首字节 0 时剥掉报告 id，再按 attackshark_x66.parse_reply 解析。
fn parse_sonix(reply: &[u8]) -> Option<Battery> {
    let data = if reply.len() == 33 && reply[0] == 0 {
        &reply[1..]
    } else {
        reply
    };
    if data.len() < 5 || data[..3] != [0x20, 0x01, 0x00] {
        return None;
    }
    let level = data[3];
    if level > 100 {
        return None;
    }
    Some((level, None))
}

struct AjazzAk980V2;

impl Provider for AjazzAk980V2 {
    fn name(&self) -> &'static str {
        "ajazz_ak980_v2"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        sonix_poll(
            instance,
            collections,
            0x0c45,
            0xfefe,
            Some(3),
            ajazz_ak980_product,
            "ajazz_ak980_v2",
            "黑爵 AK980",
        )
    }
}

/// Python `AjazzAk980V2Provider.matches`：casefold().split() 后若首词是
/// ajazz/黑爵 则丢掉，剩余首词必须是 ak980 或 ak980v2。
fn ajazz_ak980_product(product: &str) -> bool {
    let folded = product.to_lowercase();
    let mut tokens = folded.split_whitespace();
    let mut first = tokens.next().unwrap_or("");
    if first == "ajazz" || first == "黑爵" {
        first = tokens.next().unwrap_or("");
    }
    first == "ak980" || first == "ak980v2"
}

struct GanssGs3104tPro;

impl Provider for GanssGs3104tPro {
    fn name(&self) -> &'static str {
        "ganss_gs3104t_pro"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        sonix_poll(
            instance,
            collections,
            0x05ac,
            0x024f,
            None,
            |p| p.trim().to_lowercase() == "gs3104t-pro 2.4g",
            "ganss_gs3104t_pro",
            "GANSS GS3104T Pro",
        )
    }
}

/// `_SonixKeyboardStatusProvider` 的公共查询：FF60:0061，33/33 报告长度，超时 0.5s。
fn sonix_poll(
    instance: &str,
    collections: &[Collection],
    vid: u16,
    pid: u16,
    iface: Option<u8>,
    product_ok: impl Fn(&str) -> bool,
    key: &'static str,
    name: &'static str,
) -> Vec<Status> {
    if parse_instance_vid_pid(instance) != Some((vid, pid)) {
        return Vec::new();
    }
    let request = make_x66_request();
    for col in collections.iter().filter(|c| {
        c.vid == vid
            && c.pid == pid
            && c.usage_page == 0xff60
            && c.usage == 0x0061
            && iface.is_none_or(|i| c.interface == Some(i))
            && c.input_len == 33
            && c.output_len == 33
            && product_ok(&c.product)
    }) {
        if let Some((level, charging)) = read_interrupt(
            col,
            &request,
            parse_sonix,
            Duration::from_millis(500),
        ) {
            return vec![status(key, name, "keyboard", key, level, charging)];
        }
    }
    Vec::new()
}

// ---------------------------------------------------------------------------
// 被动只读 provider（_PassiveBatteryProvider）
// ---------------------------------------------------------------------------

/// Python `_PassiveBatteryProvider`：只读句柄上 drain 最多 64 帧，保留最后一次
/// 成功电量。Rust 无 HID path 状态，故每次 poll 打开句柄并用 Mutex 保存 _reading。
struct PassiveProvider {
    name: &'static str,
    device_name: &'static str,
    kind: &'static str,
    vid: u16,
    pid: u16,
    sizes: &'static [usize],
    decode: fn(&[u8]) -> Option<u8>,
    last: Mutex<Option<u8>>,
}

impl PassiveProvider {
    fn new(
        name: &'static str,
        device_name: &'static str,
        kind: &'static str,
        vid: u16,
        pid: u16,
        sizes: &'static [usize],
        decode: fn(&[u8]) -> Option<u8>,
    ) -> Self {
        Self { name, device_name, kind, vid, pid, sizes, decode, last: Mutex::new(None) }
    }
}

impl Provider for PassiveProvider {
    fn name(&self) -> &'static str {
        self.name
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        if parse_instance_vid_pid(instance) != Some((self.vid, self.pid)) {
            return Vec::new();
        }
        for col in collections.iter().filter(|c| {
            c.vid == self.vid && c.pid == self.pid && self.sizes.contains(&c.input_len)
        }) {
            let Some(mut handle) = col.open() else { continue };
            let mut latest = *self.last.lock().unwrap();
            for _ in 0..PASSIVE_READS {
                let Some(reply) = handle.read(Instant::now() + DRAIN_TIMEOUT) else {
                    break;
                };
                if let Some(level) = (self.decode)(&reply) {
                    latest = Some(level);
                }
            }
            if let Some(level) = latest {
                *self.last.lock().unwrap() = Some(level);
                // Python 传 charging_known=False，故 charging=None。
                return vec![status(
                    self.name,
                    self.device_name,
                    self.kind,
                    self.name,
                    level,
                    None,
                )];
            }
        }
        Vec::new()
    }
}

/// InphicIn9NearlinkProvider.decode：64 字节，`06 FA 03 00 00 03` 前缀，byte 6 为 1..100。
fn parse_inphic(reply: &[u8]) -> Option<u8> {
    if reply.len() == 64 && reply.starts_with(&[0x06, 0xfa, 0x03, 0x00, 0x00, 0x03]) {
        let level = reply[6];
        if (1..=100).contains(&level) {
            return Some(level);
        }
    }
    None
}

fn passive(
    name: &'static str,
    device_name: &'static str,
    kind: &'static str,
    vid: u16,
    pid: u16,
    sizes: &'static [usize],
    decode: fn(&[u8]) -> Option<u8>,
) -> Box<dyn Provider> {
    Box::new(PassiveProvider::new(name, device_name, kind, vid, pid, sizes, decode))
}

/// AjazzAk820MaxPlusProvider.decode：8 字节 `AA 55 CC 33 0E` 前缀，byte 5 为 1..100。
fn parse_ak820(reply: &[u8]) -> Option<u8> {
    if reply.len() == 8 && reply.starts_with(&[0xaa, 0x55, 0xcc, 0x33, 0x0e]) {
        let level = reply[5];
        if (1..=100).contains(&level) {
            return Some(level);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// NuphyWh80Provider（0x19F5:0x8F01，0001:0000，iface 1）
// ---------------------------------------------------------------------------

struct NuphyWh80;

impl Provider for NuphyWh80 {
    fn name(&self) -> &'static str {
        "nuphy_wh80"
    }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        if parse_instance_vid_pid(instance) != Some((0x19f5, 0x8f01)) {
            return Vec::new();
        }
        for col in collections.iter().filter(|c| {
            c.vid == 0x19f5
                && c.pid == 0x8f01
                && c.usage_page == 0x0001
                && c.usage == 0x0000
                && c.interface == Some(1)
                && c.input_len == 65
                && c.output_len == 65
        }) {
            // Python: mode = read_value(0x04, 0, 16)；非法或 >3 则返回 None。
            let Some(mode) = read_nuphy_value(col, 0x04, 0, 16) else { continue };
            if mode > 3 {
                continue;
            }
            // value = read_value(0x05, mode*64+32, 1)；只取低 7 位作为电量。
            let Some(value) = read_nuphy_value(col, 0x05, mode as usize * 64 + 32, 1) else {
                continue;
            };
            let level = value & 0x7f;
            if level > 100 {
                continue;
            }
            return vec![status(
                "nuphy_wh80",
                "NuPhy WH80",
                "keyboard",
                "nuphy_wh80",
                level,
                None,
            )];
        }
        Vec::new()
    }
}

/// Python `read_value` 的 request：`(0, 0x55, cmd, 0, (size+low+high)&0xFF,
/// size, low, high, 0).ljust(65, b"\0")`。
fn make_nuphy_request(command: u8, offset: usize, size: usize) -> [u8; 65] {
    let low = (offset & 0xff) as u8;
    let high = (offset >> 8) as u8;
    let mut frame = [0u8; 65];
    frame[..9].copy_from_slice(&[
        0,
        0x55,
        command,
        0,
        (size as u8).wrapping_add(low).wrapping_add(high),
        size as u8,
        low,
        high,
        0,
    ]);
    frame
}

/// Python `read_value.decode`：65 字节首字节 0 时剥掉报告 id；要求 64 字节、
/// 首字节 AA/55、命令回显、且不是自己发出的请求回显，电量在 byte 8。
fn parse_nuphy_reply(reply: &[u8], command: u8, request: &[u8]) -> Option<u8> {
    let data = if reply.len() == 65 && reply[0] == 0 {
        &reply[1..]
    } else {
        reply
    };
    if data.len() != 64
        || !matches!(data[0], 0xaa | 0x55)
        || data[1] != command
        || data == &request[1..]
    {
        return None;
    }
    Some(data[8])
}

fn read_nuphy_value(col: &Collection, command: u8, offset: usize, size: usize) -> Option<u8> {
    let request = make_nuphy_request(command, offset, size);
    read_interrupt(
        col,
        &request,
        |reply| parse_nuphy_reply(reply, command, &request).map(|level| (level, None)),
        Duration::from_millis(300),
    )
    .map(|(level, _)| level)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- mchose 0900 帧构造器（与 mchose.rs 测试同布局）----
    fn mc_frame(payload: &[u8]) -> Vec<u8> {
        let mut frame = vec![0u8; 64];
        frame[..6].copy_from_slice(&[0x4d, 0x01, 0x01, payload.len() as u8, 0x00, 0x09]);
        frame[8..8 + payload.len()].copy_from_slice(payload);
        let end = 8 + payload.len();
        frame[end] = xor8(&frame[2..end]);
        frame
    }

    fn mc_payload(level: u8, charge: u8) -> Vec<u8> {
        let mut p = vec![0u8; 13];
        p[..2].copy_from_slice(&[0x37, 0x38]);
        p[11] = charge;
        p[12] = level;
        p
    }

    // ---- MchoseK7Ultra ----
    fn k7_ultra_reply(level: u8, charge: u8, model: u16) -> Vec<u8> {
        let mut reply = vec![0u8; 21];
        reply[..4].copy_from_slice(&[0x11, 0xf9, !0x37u8, !0x38u8]);
        reply[4] = !(model as u8);
        reply[5] = !((model >> 8) as u8);
        reply[11] = !level; // parse_status: pay[9] = !reply[11]
        reply[12] = !charge; // pay[10] = !reply[12]
        reply
    }

    #[test]
    fn k7_ultra_parse() {
        let reply = k7_ultra_reply(55, 1, 1);
        let (level, charging, signature) = parse_k7_ultra(&reply).unwrap();
        assert_eq!(level, 55);
        assert_eq!(charging, Some(true));
        assert_eq!(signature, &reply[2..13]);
        assert_eq!(parse_k7_ultra(&k7_ultra_reply(55, 0, 1)).unwrap().1, Some(false));
        // charge 不是 0/1：电量仍可读，充电状态未知。
        assert_eq!(parse_k7_ultra(&k7_ultra_reply(55, 2, 1)).unwrap().1, None);
        // 非法：错误报告 id、model 为 0、电量超范围、短帧。
        let mut bad = k7_ultra_reply(55, 1, 1);
        bad[0] = 0x12;
        assert!(parse_k7_ultra(&bad).is_none());
        assert!(parse_k7_ultra(&k7_ultra_reply(55, 1, 0)).is_none());
        assert!(parse_k7_ultra(&k7_ultra_reply(101, 1, 1)).is_none());
        assert!(parse_k7_ultra(&reply[..12]).is_none());
    }

    // ---- MchoseK7V2UltraPlus / 1015 ----
    #[test]
    fn mc_1014_parse() {
        let frame = mc_frame(&mc_payload(85, 1));
        assert_eq!(parse_mc_1014(&frame), Some((85, Some(true))));
        let frame = mc_frame(&mc_payload(85, 0));
        assert_eq!(parse_mc_1014(&frame), Some((85, Some(false))));
        // 非法：校验位之后非零、电量为 0。
        let mut bad = mc_frame(&mc_payload(85, 1));
        bad[22] = 1;
        assert_eq!(parse_mc_1014(&bad), None);
        assert_eq!(parse_mc_1014(&mc_frame(&mc_payload(0, 1))), None);
    }

    #[test]
    fn mc_1015_parse() {
        let mut payload = vec![0u8; 20];
        payload[..4].copy_from_slice(&[0x37, 0x38, 0x23, 0x20]);
        payload[10] = 1; // 必须非零
        payload[11] = 1; // charging
        payload[12] = 78; // level
        let frame = mc_frame(&payload);
        assert_eq!(parse_1015(&frame), Some((78, Some(true))));
        // 非法：状态页签名不符、byte 10 为 0、payload 太短、校验破坏。
        let mut bad_payload = payload.clone();
        bad_payload[2] = 0x00;
        assert_eq!(parse_1015(&mc_frame(&bad_payload)), None);
        let mut bad_payload = payload.clone();
        bad_payload[10] = 0;
        assert_eq!(parse_1015(&mc_frame(&bad_payload)), None);
        assert_eq!(parse_1015(&mc_frame(&mc_payload(85, 1))), None);
        let mut bad = frame.clone();
        bad[29] = 1;
        assert_eq!(parse_1015(&bad), None);
    }

    // ---- Sonix ----
    #[test]
    fn sonix_request_and_parse() {
        let request = make_x66_request();
        assert_eq!(request[..3], [0x00, 0x20, 0x01]);
        assert_eq!(request[32], 0x21);
        assert!(request[3..32].iter().all(|&b| b == 0));

        let mut reply = [0u8; 33];
        reply[1..5].copy_from_slice(&[0x20, 0x01, 0x00, 64]);
        assert_eq!(parse_sonix(&reply), Some((64, None)));
        // hidraw 可能剥掉报告 id：32 字节也能解析。
        assert_eq!(parse_sonix(&reply[1..]), Some((64, None)));
        // 非法：命令前缀不符、电量超 100、太短。
        let mut bad = reply;
        bad[1] = 0x21;
        assert_eq!(parse_sonix(&bad), None);
        let mut bad = reply;
        bad[4] = 101;
        assert_eq!(parse_sonix(&bad), None);
        assert_eq!(parse_sonix(&reply[..4]), None);
    }

    #[test]
    fn sonix_product_matchers() {
        for name in [
            "AJazz AK980 V2",
            "ajazz ak980v2 2.4g",
            "黑爵 AK980 V2",
            "ak980",
            "ak980v2",
        ] {
            assert!(ajazz_ak980_product(name), "{name}");
        }
        for name in ["AULA F87 Pro V2D", "ajazz ak820", "gs3104t-pro 2.4g", ""] {
            assert!(!ajazz_ak980_product(name), "{name}");
        }
        let ganss = |p: &str| p.trim().to_lowercase() == "gs3104t-pro 2.4g";
        assert!(ganss(" GS3104T-Pro 2.4G "));
        assert!(!ganss("ak980v2"));
    }

    // ---- 被动只读 ----
    #[test]
    fn inphic_parse() {
        let mut reply = vec![0u8; 64];
        reply[..6].copy_from_slice(&[0x06, 0xfa, 0x03, 0x00, 0x00, 0x03]);
        reply[6] = 88;
        assert_eq!(parse_inphic(&reply), Some(88));
        // 非法：前缀不符、电量为 0、长度不符。
        let mut bad = reply.clone();
        bad[0] = 0x07;
        assert_eq!(parse_inphic(&bad), None);
        let mut bad = reply.clone();
        bad[6] = 0;
        assert_eq!(parse_inphic(&bad), None);
        assert_eq!(parse_inphic(&reply[..63]), None);
    }

    #[test]
    fn ak820_parse() {
        let mut reply = [0u8; 8];
        reply[..6].copy_from_slice(&[0xaa, 0x55, 0xcc, 0x33, 0x0e, 80]);
        assert_eq!(parse_ak820(&reply), Some(80));
        // 非法：头部不符、电量为 0、长度不符。
        let mut bad = reply;
        bad[1] = 0x00;
        assert_eq!(parse_ak820(&bad), None);
        let mut bad = reply;
        bad[5] = 0;
        assert_eq!(parse_ak820(&bad), None);
        assert_eq!(parse_ak820(&reply[..7]), None);
    }

    // ---- Nuphy ----
    #[test]
    fn nuphy_request_and_parse() {
        let request = make_nuphy_request(0x04, 0, 16);
        assert_eq!(request[..9], [0, 0x55, 0x04, 0, 16, 16, 0, 0, 0]);
        assert_eq!(request.len(), 65);
        let request2 = make_nuphy_request(0x05, 0xa0, 1);
        assert_eq!(request2[..9], [0, 0x55, 0x05, 0, 0xa1, 1, 0xa0, 0, 0]);

        let mut payload = [0u8; 64];
        payload[0] = 0xaa;
        payload[1] = 0x04;
        payload[8] = 2;
        let mut reply = [0u8; 65];
        reply[1..].copy_from_slice(&payload);
        assert_eq!(parse_nuphy_reply(&reply, 0x04, &request), Some(2));
        // 无报告 id 的 64 字节布局。
        assert_eq!(parse_nuphy_reply(&payload, 0x04, &request), Some(2));
        // 非法：请求回显、命令不符、首字节不是 AA/55、长度不符。
        let mut echo = [0u8; 65];
        echo[1..].copy_from_slice(&request[1..]);
        assert_eq!(parse_nuphy_reply(&echo, 0x04, &request), None);
        assert_eq!(parse_nuphy_reply(&reply, 0x05, &request), None);
        let mut bad = reply;
        bad[1] = 0x11;
        assert_eq!(parse_nuphy_reply(&bad, 0x04, &request), None);
        assert_eq!(parse_nuphy_reply(&reply[..64], 0x04, &request), None);
    }
}
