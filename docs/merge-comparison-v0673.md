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
| `src/tray.rs`、`src/main.rs`、`src/app.rs`、`src/extras.rs`、`src/model.rs` | **开机启动三态**：新增 `AutostartState::{Off,On,DisabledByWindows}`；读 `StartupApproved\Run` 前 4 字节（3 / 7）判断被 Windows 禁用，菜单首项改「开机启动（Windows 已禁用）」且不勾选；`set_autostart` 返回带原因的 `Result`（路径过长 / 打不开启动项 / 登记删除失败）；`State` 不再携带 autostart，右键时现读；设置页按三态展示并在禁用时提示去系统设置。定制侧保留 `--boot` 自启参数 |
| `src/performance_ui.rs`、`src/app.rs`、`src/resident_settings.rs` | **常驻指标按本机可用性过滤**：新增 `live_performance_metrics()`（勾选掩码 ∩ 本机采得到），整条显示、横条/侧栏绘制与宽度、设置页缩略统一用它；没有显卡功耗读数时不再留一格永远「—」 |
| `src/extras.rs`、`spike/{market_state,market_browse_ui,local_ui}.rs` | **插件集市上架提示**：新增 `market-listings.json`（known/unread id 集合）+ 15 分钟轮询；首次加载只建基线，之后新 id 才标未读；版本升级/已撤回不提示。侧栏「插件」项画「上新」点、hover 列最多 5 个、点击直达正式集市并把新插件排到最前、清未读。定制版没有 Published 排序，用「最近更新」替代 |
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

## 未融合（已逐项评估，结论写在这里）

| 项 | 上游改动 | 结论与原因 |
|---|---|---|
| 分层窗口读回重试（`src/layered.rs`、`src/native.rs`、`src/main.rs`） | `present_readback` 改返回 `Option<bool>`（`None` = 这帧不可用，要重取），并用 `resident_pill` 校验读回是否真的覆盖岛体 | **不适用**：定制版 `native.rs` 的 `wants_frames()` 是恒 `false` 的桩（D3D11 + DComp 不走分层窗口读回），整条链路是死代码，`main.rs` 里对应分支根本不执行。 |
| 电量组件元数据（`src/bt/halo_component.rs`） | Python 电量组件 1.19.2 → 1.19.7，缓存版本号、`verified_install` 记录 | **不适用**：定制版装的是 Rust 组件 `daozai-halo.exe`（自建 `gitee.com/ireinasuki/daozai-halo-plugins`），与上游的 Python 组件资产体系不同。 |
| `src/quota_ui.rs` | 把测试里写死的过期时间戳换成 `now + 30 天` | **不需要**：定制版该用例用的是 `4102444800`（2100 年），本来就不会过期。 |
| 上游新增测试（`src/ui_tests.rs` 等） | 4 条新用例 | 已移植 3 条并按定制设计适配（功耗可选/顺序/持久化、无线接收器读数到列表详情常驻、歌词组合样式岛内+展开页）。剩下 `performance_network_presents_upload_first` 未移植：定制版保留「下载优先」的显示顺序，属设计差异。 |
| `src/bluetooth_ui_tests.rs` | 上游在该文件加了用例 | **该文件在定制仓库里是孤儿**：没有任何模块引用它（`lib.rs` 的 `mod bluetooth_ui` 指向 `bluetooth_ui.rs`），700+ 行测试根本不参与编译，往里加用例也不会运行。相关用例已改放到 `ui_tests.rs`。 |
| `spike/market.rs`、`spike/market_metrics.rs` | **发布时间排序 / stable 索引元数据**：`PUBLICATIONS_FILE`（`catalog.json.published.json`）、`published_at()`、`MarketSort::Published`，以及 `open_stable_view` 的 stable 端点 | **未采纳**：定制版排序只有「下载量 / 最近更新 / 名称」，也没有发布时间数据。上新提示改用「最近更新」+ `new_listings` 置顶，用户看到的效果一致；stable 端点属 PR 分支体系。 |
| `src/side_dock.rs`、`spike/pinned.rs` | `display.draw_side` / `pinned_name` / `navigation_icon` | **不适用**：依赖插件画布 API，属 `pr/d3d11-037-*` 分支的接口，定制 `main` 没有。 |
| `vendor/halo-battery/**` | Python 电量栈全部改动 | **不适用**：定制版已用 `vendor/halo-rust` + `src/bt/*` 的 Rust 实现取代。 |

## 验证

- `cargo check --locked --profile dev-release --lib`：**0 error**
- `cargo check --locked --profile dev-release --lib --tests`：**0 error**
- `cargo check --locked --profile dev-release --bins`：**0 error**
- `cargo check --locked --profile dev-release --features sdk-js,sdk-material --lib`：**0 error**
- 全量测试（`--profile dev-release`，`DAOZAI_DATA_DIR=merge-work/test-data`，`--test-threads=1`）：**1727 passed / 0 failed / 144 ignored**
  （合并前基线 1692；多出的 35 条含上游 0.6.73 自带用例与本次新增的 6 条用例）
- 遮蔽复核：`repaint_after` / `next_hit` / `file_drop_zone` 的定义处数与 `main` 完全一致
  （app.rs 3/1/2，main.rs 2），自动合并文件无重复函数定义，无新增遮蔽。

## 状态声明

| 项 | 状态 |
|---|---|
| 是否打包 | 否 |
| 是否部署 | 否 |
| 是否推 origin | 否 |
| 是否发 Release | 否 |
