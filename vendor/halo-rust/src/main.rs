//! 岛仔无线电量组件（Rust 版）—— stdin/stdout JSON 协议兼容 Python 组件。
mod activity;
mod hid;
mod protocol;
mod providers;
mod winusb;

use protocol::{Poll, Ready, Reply, Reading, VERSION, UPSTREAM, MAX_LINE};
use std::io::{self, BufRead, Read as _, Write};
use std::time::Duration;

fn write_json<T: serde::Serialize>(stream: &mut impl Write, value: &T) -> io::Result<()> {
    let data = serde_json::to_vec(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if data.len() >= MAX_LINE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "回复超出尺寸限制"));
    }
    stream.write_all(&data)?;
    stream.write_all(b"\n")?;
    stream.flush()
}

fn licenses() -> io::Result<()> {
    // 旧 Python 组件已移除，其上游 LICENSE / credits.md 保留在 crate 内，
    // --licenses 继续可用（与 THIRD_PARTY_NOTICES.txt 的说明一致）。
    let licenses = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("upstream-licenses");
    for name in ["LICENSE", "credits.md"] {
        let path = licenses.join(name);
        if path.is_file() {
            let mut out = io::stdout().lock();
            writeln!(out, "{}", path.file_name().unwrap_or_default().to_string_lossy())?;
            let mut data = Vec::new();
            std::fs::File::open(&path)?.read_to_end(&mut data)?;
            out.write_all(&data)?;
            writeln!(out)?;
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--licenses") {
        let _ = licenses();
        return;
    }
    if args.get(1).map(|s| s.as_str()) != Some("--stdio") {
        std::process::exit(2);
    }

    // Python 侧 InstanceGuard：同名全局 mutex 已存在时直接退出，避免两个 worker
    // 同时抢 HID 设备；权限不足创建失败时只记日志继续，不让组件因此失效。
    let _guard = match providers::instance_guard::InstanceGuard::acquire() {
        Ok(guard) => Some(guard),
        Err(providers::instance_guard::GuardError::AlreadyRunning) => {
            eprintln!("[halo] 已有 daozai-halo 实例在运行，退出");
            std::process::exit(1);
        }
        Err(error) => {
            eprintln!("[halo] {error}，跳过单实例保护");
            None
        }
    };

    let mut engine = providers::Engine::new();
    // 统一注册入口：simple + compx 等全部协议族（见 providers::all_providers）。
    let providers = providers::all_providers();
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();

    if write_json(&mut stdout, &Ready { version: VERSION, event: "ready", upstream: UPSTREAM }).is_err() {
        std::process::exit(1);
    }

    // 默认常驻记录每次轮询的电量读数；DAOZAI_HALO_LOG=0 可显式关闭。
    let verbose = std::env::var("DAOZAI_HALO_LOG").map(|v| v != "0").unwrap_or(true);
    let mut input = stdin.lock();
    loop {
        let mut line = Vec::new();
        let n = input.read_until(b'\n', &mut line).unwrap_or(0);
        if n == 0 { break; }
        if line.len() > MAX_LINE {
            eprintln!("请求超出尺寸限制");
            break;
        }
        let poll: Poll = match serde_json::from_slice(&line) {
            Ok(p) => p,
            Err(e) => { eprintln!("无效请求: {e}"); continue; }
        };
        if let Err(e) = poll.validate() {
            eprintln!("无效请求: {e}");
            continue;
        }
        let devices: Vec<Reading> = engine.poll(&poll.receivers, &providers);
        if verbose {
            for d in &devices {
                // key 只是设备实例去重用的长 hash，排障用不到全量；截前 8 位即可，
                // 这样单行从约 250B 降到约 180B，常驻日志更省。
                let short_key = d.key.chars().take(8).collect::<String>();
                eprintln!(
                    "[halo] key={} name={} vid={:04x} pid={:04x} level={:?} charging={:?} online={} approx={} fresh={} age={:?} instance={}",
                    short_key, d.name, d.vid, d.pid, d.level, d.charging, d.online,
                    d.approximate, d.fresh, d.age_ms, d.usb_instance
                );
            }
        }
        let reply = Reply { version: VERSION, id: poll.id, devices };
        if write_json(&mut stdout, &reply).is_err() { break; }
    }
}

/// 预留：进程退出前的宽限期（与 Python 的 close timeout 语义一致）。
#[allow(dead_code)]
fn shutdown_grace() -> Duration { Duration::from_millis(500) }
