//! VGN / VXE / ATK 的 Weisheng 键盘电量协议（WiFi 接收器 320F:5088 / 有线 320F:5055）。
//! 协议来自 HaloBattery(providers/atk_keyboard.py, MIT) 与
//! Wireless-Device-Battery-Monitor(src/drivers/evision.rs, GPL-3.0)，并用
//! WebHID 原始回包在本机 V98pro V2 上验证过。
//!
//! report 4 / collection FF1C:0092：
//!   TX  04 SL SH 1A 06 00 ...      SL/SH = 递增序列号，06 = VGN 变体
//!   RX  04 SL SH 1A 06 00 00 00 PP ST
//! 回包最多可能 1 秒后才到，所以超时给到 2.5 秒。
use crate::hid::Collection;
use crate::providers::{Provider, Status};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

const VID: u16 = 0x320F;
const RECEIVER: u16 = 0x5088;
const CABLE: u16 = 0x5055;
const TIMEOUT: Duration = Duration::from_millis(2500);
static SEQUENCE: AtomicU16 = AtomicU16::new(0);

pub fn all_providers() -> Vec<Box<dyn Provider>> {
    vec![Box::new(WeishengKeyboard)]
}

struct WeishengKeyboard;

impl Provider for WeishengKeyboard {
    fn name(&self) -> &'static str { "vgn" }

    fn poll(&self, instance: &str, collections: &[Collection]) -> Vec<Status> {
        if !instance.contains("VID_320F") || !(instance.contains("PID_5088") || instance.contains("PID_5055")) {
            return Vec::new();
        }
        for collection in collections {
            if collection.vid != VID || !matches!(collection.pid, RECEIVER | CABLE) {
                continue;
            }
            if collection.usage_page != 0xff1c || collection.usage != 0x0092 || collection.interface != Some(1) {
                continue;
            }
            let Some(mut handle) = collection.open() else { continue };
            let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed) as u16;
            let mut request = vec![0u8; 64];
            request[..6].copy_from_slice(&[
                4,
                (seq & 0xff) as u8,
                (seq >> 8) as u8,
                0x1a,
                0x06,
                0,
            ]);
            let deadline = Instant::now() + TIMEOUT;
            if !handle.write(&request, deadline) {
                continue;
            }
            while Instant::now() < deadline {
                let Some(frame) = handle.read(deadline) else { break };
                if let Some((level, charging)) = parse_report(&frame, seq) {
                    let mut status = Status::new("vgn:keyboard", "VGN V98pro V2");
                    status.kind = "keyboard".into();
                    status.level = Some(level);
                    status.charging = Some(charging);
                    status.source = "vgn-weisheng".into();
                    return vec![status];
                }
            }
        }
        Vec::new()
    }
}

/// 只接受与本次序列号匹配、命令回显正确的电量回包。
fn parse_report(frame: &[u8], seq: u16) -> Option<(u8, bool)> {
    if frame.len() < 10
        || frame[0] != 4
        || frame[1] != (seq & 0xff) as u8
        || frame[2] != (seq >> 8) as u8
        || frame[3] != 0x1a
        || frame[4] != 0x06
        || frame[5] != 0
        || frame[6] != 0
    {
        return None;
    }
    let level = frame[8];
    if level > 100 {
        return None;
    }
    Some((level, frame[9] != 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_and_captured_reply() {
        let mut reply = [0u8; 64];
        reply[..10].copy_from_slice(&[4, 5, 0, 0x1a, 6, 0, 0, 0, 0x56, 0]);
        assert_eq!(parse_report(&reply, 5), Some((86, false)));
        reply[9] = 1;
        assert_eq!(parse_report(&reply, 5), Some((86, true)));
        // 错序列号、错命令、超范围电量都要丢弃。
        assert_eq!(parse_report(&reply, 6), None);
        reply[3] = 0x1b;
        assert_eq!(parse_report(&reply, 5), None);
    }
}
