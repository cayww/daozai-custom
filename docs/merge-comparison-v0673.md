# 上游 v0.6.73 合并对照（2026-12-02）

## 基线

| 项 | 值 |
|---|---|
| 定制分支 | `main` @ `860afee4`（定制版 1.4.10，上游基线 v0.6.72） |
| 上游目标 | `upstream/main` @ `5b9395fb` = tag `v0.6.73` |
| 上游区间 | v0.6.72..v0.6.73 共 **121 提交 / 110 文件 / +6350 −896** |
| 合并分支 | `merge-upstream-v0673` |
| 合并提交 | `ff24d18f`（47 文件 / +5526 −2477） |
| 编译适配提交 | `ff0bb6e8`（11 文件） |
| 功能移植提交 | `a376f277`（歌词组合样式接线 / 功耗显示 / Gitee 大小写，6 文件 +135 −12） |
| 对照表提交 | `ad44a4b5` |

上游 0.6.73 的内容集中在四块：无线接收器电量（Python 侧 + Rust 侧）、LRC 自带时间校准、
CPU/GPU 功耗采集、插件集市与歌词组合样式。

## 冲突统计

64 处冲突，分三类：

| 类型 | 数量 | 处理 |
|---|---|---|
| 删除/修改（`DU`） | 32 | `vendor/halo-battery/**` 全部保留删除：定制版已用 `vendor/halo-rust`（126 文件）取代 Python 电量栈。上游在 0.6.73 新增的 2 个 python 测试文件也一并移除，避免「只删一半」留下孤立的半套 Python 树。 |
| 内容（`UU`） | 32 | 定制版对这些文件重写幅度极大（忽略空白后差异仍达数千行），git 无法按行对齐，全部先取定制侧，再按需把上游功能移植回去。 |

## 融合（双方都改，按优取舍）

| 文件 | 最终结果 |
|---|---|
| `Cargo.toml` / `Cargo.lock` / `app.rc` | 保留定制版本号 `1.4.10` 与 `@DAOZAI_VERSION_COMMAS@` 版本模板，不取上游 0.6.73 |
| `assets/builtin-usb-receivers.json` | 定制 452 条为基 + 上游新增 40 条 = **492 条**；补 `046D:C547` 的 `logitech-hidpp-2` 协议（缺了读不到电量） |
| `CHANGELOG.md` | 定制全文（1034 行）保留，另补入上游 `## v0.6.73` 段（28 行） |
| `docs/next-release-notes.txt` | 定制 2 条性能说明 + 上游 0.6.73 正文合并 |
| `src/bt/receivers.rs` | 上游 8 个补丁块**全部套用**（+276/−11）：GANSS GS3104T Pro / Sonix / 维咖 NUT108 / Haute 4DS 识别、`receiver_snapshot_with_product` 重构、按产品名确认共用 ID。与上游仅差 1 行定制保留（`ui_message` 同步） |
| `src/lib.rs` | 补 `pub(crate) mod lyrics_style;` |
| `src/side_dock.rs` | `PINNED_HEIGHT` 改 `pub(crate)`（上游 spike 需要） |
| `src/app.rs` | `performance.tick(...)` → `tick_requested(...)`；常驻功耗位按 `performance_visible_metrics() & Metric::POWER_MASK` 传入（收起态常驻栏才会持续采样功耗） |
| `src/lyrics_style.rs` | 新增文件。两处按定制 egui pin 适配：`Glyph::section_index` 在定制 pin 里是私有的，改用字形出现顺序对齐映射（空白字形也占号）；`PlacedRow.row` 是 `Arc<Row>`，改字形顶点前用 `Arc::make_mut` |
| `spike/plugin_interactions.rs` | `status_page_height` 补第 3 个参数 `false` |
| `src/model.rs` | 组合键支持 SPACE/空格；`performance_metrics` 掩码 `0x3ff`→`0x0fff`；新增 `island_lyric_style` / `expanded_lyric_style`（默认开，含 parse/serialize） |
| `src/app.rs`、`src/pages.rs`、`src/extras.rs` | **歌词组合样式接线**：`app.rs` 增 `island_lyric_style_map`，`update_island_lyric_layout` 用 `lyrics_style::job` 排版（无限宽单行，沿用定制横向滚动/居中口径），`shared_header` 改走 `lyrics_style::draw`；`pages.rs` 展开页当前句走样式渲染（字号/宽度先乘 `c.s`，因为样式层直连 painter、不走 `paint_galley` 的统一缩放）；`extras.rs` 加两个开关，仅插件提供样式时出现 |
| `src/performance_ui.rs` | **功耗显示**：`Metric::CpuPower` / `GpuPower` 的配色分支、`resident_metric_label`（GPU 整卡/封装/核心）、常驻横条与侧栏标签、CPU 详情「封装功耗」行（替换峰值行，峰值改由小节标题承载）、GPU 详情「功耗」行 |
| `src/updates.rs` | **Gitee 附件名大小写**：`mirror_redirect` 改为按目录 + 文件名 `eq_ignore_ascii_case` 匹配，补小写用例 |

## 合入（上游新增直接纳入）

- 电量栈：`src/bt/{bt,compat,halo_worker,state,usb_battery,usb_battery_protocols*,usb_hid,windows}.rs`、
  `src/bt/state_tests.rs`（Rust 侧接收器协议与状态机）
- 性能：`src/performance.rs`、`src/performance/windows.rs`、`cpu_temperature.rs`，
  新增 `windows/cpu_native.rs`、`windows/gpu_power.rs`（CPU 封装功耗 / 显卡功耗采集）
- 歌词：`src/lyrics.rs`（LRC 自带时间校准）、`src/rtl_text.rs`、新增 `src/lyrics_style.rs`
- 插件：`src/plugin_status.rs`、`plugin_status_ui.rs`、`plugin_status_ui_tests.rs`、
  `docs/plugins/sdk-v1-design.md`、`sdk-v1.schema.json`、`docs/plugins/examples/*.json`
- 其他：`src/kuwo.rs`、`src/wechat.rs`、`src/bodian.rs`、`src/messenger/ui_tests.rs`
- 工具：`tools/cpu-temperature-probe/`（C# 探针，独立工具，不参与 cargo 构建）
- spike：`appearance_assets.rs`、`local_tests.rs`、`local_management_test.rs`、
  `market_metrics.rs`、`plugin_interactions_tests.rs`、`market_publications.json`

## 未融合（保留定制，逐项原因）

| 文件 | 上游改动 | 未采纳原因 |
|---|---|---|
| `src/tray.rs` | **开机启动三态**（+191）：新增 `AutostartState::{Off,On,DisabledByWindows}`，读 `StartupApproved\Run` 的前 4 字节（3 / 7）判断启动项是否被 Windows 禁用，菜单首项文案随之变成「开机启动（Windows 已禁用）」；`set_autostart` 改为返回带原因的 `Result`（路径过长、打不开启动项、登记/删除失败）；`autostart_enabled()` → `autostart_status()`。 | 定制版仍是布尔 `autostart: bool`，只看注册表项在不在，读不出「被 Windows 禁用」这第三种状态。移植要连带改 `main.rs`（取状态）、`app.rs`（`Cmd::ToggleAutostart` → `SetAutostart(bool)`）、`extras.rs`（设置行）、`model.rs`（类型），是独立一轮的小改造。托盘菜单的 6 个菜单项两边其实一致。 |
| `src/extras.rs`、`spike/market_state.rs` | **插件集市上架提示**：设置侧栏「插件」项挂 `sidebar_market_listings`（有新上架插件时冒提示点），`poll_market_listings()` 决定轮询节奏。 | 定制版没有这两个接口（`spike/market_state.rs` 取的是定制侧版本，market 状态结构不同），要接得先移植市场状态那套结构，属独立一轮。 |
| `src/main.rs`、`src/native.rs`、`src/bt/halo_component.rs`、`src/layered.rs`、`src/quota_ui.rs` | 窗口/命中/组件层调整（约 +380） | 定制版外壳与 D3D11 自绘栈已重写（`wgc.rs`/`winit_runner.rs` 整体移除），上游这些改动依赖已被替换的调用链。 |
| `src/ui_tests.rs`、`src/bluetooth_ui_tests.rs`、`src/lyrics_switch_ui_tests.rs` | 上游新增用例（约 +196） | 断言上游布局坐标与定制版不同的 UI 分支，直接合入会失败；按项目约定需逐条标记 `__upstream_tests_off__` 并说明原因。 |
| `src/side_dock.rs` | `display.draw_side` / `pinned_name` / `navigation_icon`（+8） | 依赖插件画布 API，属 PR 分支（`pr/d3d11-037-*`）的接口，定制 main 没有。 |
| `vendor/halo-battery/**` | Python 电量栈全部改动 | 定制版已用 `vendor/halo-rust` + `src/bt/*` 的 Rust 实现取代，Python 侧改动整体不适用。 |

## 验证

- `cargo check --locked --profile dev-release --lib`：**0 error**
- `cargo check --locked --profile dev-release --lib --tests`：**0 error**
- `cargo check --locked --profile dev-release --bins`：**0 error**
- `cargo check --locked --profile dev-release --features sdk-js,sdk-material --lib`：**0 error**
- 全量测试（`--profile dev-release`，`DAOZAI_DATA_DIR=merge-work/test-data`，`--test-threads=1`）：**1721 passed / 0 failed / 144 ignored**
  （合并前基线 1692；多出的 29 条是上游 0.6.73 自带用例）
- 遮蔽复核：`repaint_after` / `next_hit` / `file_drop_zone` 的定义处数与 `main` 完全一致
  （app.rs 3/1/2，main.rs 2），自动合并文件无重复函数定义，无新增遮蔽。

## 状态声明

| 项 | 状态 |
|---|---|
| 是否打包 | 否 |
| 是否部署 | 否 |
| 是否推 origin | 否 |
| 是否发 Release | 否 |
