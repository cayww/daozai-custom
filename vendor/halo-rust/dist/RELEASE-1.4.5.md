# daozai-halo.exe v1.4.5（对齐上游 Python 组件 v1.19.7）

## 版本

- 组件发布版本：`1.4.5`（沿用 gitee `ireinasuki/daozai-halo-plugins` 的版本序列，上一版 1.4.4）
- 协议兼容声明：`UPSTREAM = "1.19.7"`（原 `1.18.0`），wire 协议 `VERSION = 1` 不变
- 产物：`daozai-halo.exe`，1,116,160 字节
- SHA256：`a808361222ae34d72db9532098da4865adda6d9a7d35016bb2f2f8ca2911ca50`

## 本次新增的协议

从上游 Python halo-battery 1.19.2 → 1.19.7 的改动翻译而来，共 38 项：

- **ROG / 小米 / ATK / HyperX / 其他**（`peripherals_a.rs`，14 项）：ROG 魔导士 Falchion、Delta II、Cetra SpeedNova；小米电竞鼠标 2、鼠标 4 Pro；ATK N9 V2 Ultra、Nano-M；HyperX Stinger Core；前行者 S9 Pro、IPI 奇 Pro、机械师 L8 Max、飞智 APEX5、狼蛛 F87 Pro V2D、HECATE G4M Pro。
- **迈从 / Sonix / 黑爵 / GANSS / Inphic / Nuphy**（`peripherals_b.rs`，8 项）：迈从 K7 Ultra、K7 V2 Ultra+（3837:1014）、1015 键盘（3837:1015）；黑爵 AK980 V2、AK820 MAX PLUS；GANSS GS3104T Pro；Inphic In9 Nearlink；Nuphy WH80。
- **VGN / 华发 / 前行者**（`peripherals_c.rs`，14 项）：VGN 蜻蜓 3 Pro / SE / Turbo+、F1V5、F2、S99、V87 Pro V2、V98 Pro V4（含 Alternate / Timi）；EWEADN X87 V2 / 1K；Zornher ZH980；Dareu EK87 Pro。
- **手工补充**（2 项）：雷柏 VT9 Air（24AE:1200，00 / A5 / 02 三连接轮换主动查询）；AM Infinity.100（3151:5007，feature 0 回 `00 00 00 <电量>`，原 AJAZZ AJ159 APEX 的 feature 5 读法保留）。

## 已知差异

- 上游的 `report_proof`（HID report descriptor 验证）机制不予复刻；定制组件按 VID / PID / usage / interface（必要时加 product string）匹配。共享 VID/PID 的设备靠产品名或回包签名区分。
- 主程序侧 `_MAX_PROVIDERS` 已由 128 提升到 256；Rust 组件的观测上限本来就是 256，无需改动。
- 静态翻译只能保证与 Python 源码逻辑一致；**实际读数必须用真机确认**。

## 验证

- `cargo test --offline --manifest-path vendor/halo-rust/Cargo.toml`：204 + 3 passed，0 failed。
- `cargo build --offline --release`（经 `build-release.ps1`）：通过。
- 主程序 `cargo test --locked --profile dev-release --lib`：1727 passed，0 failed。

## 发布步骤（需要 token，本次未执行）

1. 把 `dist/daozai-halo.exe` 作为附件上传到 gitee release `wireless-battery-v1.4.5`（target_commitish 必填）。
2. 把 `dist/component.json` 推到 `ireinasuki/daozai-halo-plugins` 的 `master:wireless-battery/component.json`。
3. 匿名验证 raw 清单可读、附件 HTTP 200 且 size / sha256 与清单一致。
