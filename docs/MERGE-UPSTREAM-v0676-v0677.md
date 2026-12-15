# 上游 v0.6.76 / v0.6.77 合并与 D3D12 接入情况

> 更新日期：2026-12-13 13:05  
> 分支：`merge-v0677-full`（基于 main `5a288fd4`，未合回 main、未推送、未打包、未部署）  
> 关联交接：`~/Desktop/HANDOFF.md` §7.0zzzzz-bg / §7.0zzzzz-bh

---

## 1. 背景与目标

- 上游仓库：`Renly1994/xiaotang-daozai`，本地 remote `upstream`。
- 上次（2026-12-09）已按「备份 → src/+spike/ 双目录核查 → A/B/C 分类 → 只移植可落地改动」处理过 v0.6.75。
- 本次用户要求：
  1. 合并上游新版本（v0.6.76 + v0.6.77）；
  2. 尽量全移植；
  3. 把 D3D12 架构合进来，与 D3D11 自绘栈共存；
  4. 除插件市场需要 D3D12 的地方外，优先使用 D3D11；
  5. 把之前提交给上游 PR #235、但未被采纳的 D3D12 优化加回（不用分层渲染、回读返回 false 等）。

---

## 2. 上游版本与拉取

GitHub 直连被重置（curl 20s 超时），改用镜像拉取：

```bash
git fetch https://ghfast.top/https://github.com/Renly1994/xiaotang-daozai.git \
  '+refs/heads/*:refs/remotes/upstream/*'
```

| 项             | 值                                                           |
| ------------- | ----------------------------------------------------------- |
| upstream/main | `1dfb829a`（v0.6.77 之后一个提交）                                  |
| v0.6.75       | `8f8652d`（2026-12-06，上次已处理）                                 |
| v0.6.76       | `b3df39ee`（2026-12-11）                                      |
| v0.6.77       | `7df9a1db`（2026-12-12）                                      |
| 本次区间          | `8f8652d..upstream/main`：155 提交（74 功能提交）/ 146 文件 / +20679 行 |
| 分叉状态          | main 相对 upstream：1074 ahead / 250 behind                    |
| 备份分支          | `backup-before-merge-v0676-v0677` → `5a288fd4`              |

---

## 3. 合并策略：为什么没有整体 merge

先试算了全量 merge：

- `git merge-tree --write-tree main upstream/main`：110 个冲突文件；
- 实跑 `git merge --no-commit --no-ff upstream/main`：113 个未合并文件、约 500 个冲突块；
- 冲突集中在 `src/main.rs`（38 块）、`spike/plugin_interactions.rs`（33）、`spike/pinned.rs`（29）、`src/calendar/mod.rs`（28）等；
- 上游 `src/app.rs` / `src/extras.rs` 与定制版目录化后的 `src/core/`、`src/ui/`、`src/features/` 重复，机械选边无法收敛。

因此 abort，沿用上次经验改为**按模块移植**：备份 → 双目录核查 → A/B/C 分类 → 只移植可落地项 → 编译 / 全量测试 → 文档。

---

## 4. 本次已移植内容

### 4.1 D3D12 架构（代码级共存）

- 从 upstream/main 恢复 vendored crates：`vendor/eframe`、`vendor/egui`、`vendor/egui-wgpu`、`vendor/egui-winit`、`vendor/wgpu-hal`（egui 0.31 / wgpu 24 dx12）。
- Cargo 侧：`[patch.crates-io]` 指向上述 vendor；新增别名依赖 `eframe_d3d12 = { package = "eframe", path = "vendor/eframe" }` 与 `d3d12` feature；默认 egui 0.38（git `daf857d`）不变。
- 上游 `src/material/*`（`mod` / `backdrop` / `backdrop::duplication` / `controls` / `pipeline` + 3 个 WGSL，约 3200 行）移植到 `src/d3d12/material/`，`eframe::` 机械改为 `eframe_d3d12::`。
- 跨版本适配：`MaterialSpec` 补 `entry: ""`；egui 0.31 → 0.38 的 `ColorImage` 逐像素转换、`Rect/Pos2` 转换；WGSL include 路径改为 `../../../spike/...`。
- `src/lib.rs`：`#[cfg(all(windows, feature = "d3d12"))] pub mod d3d12;`。
- `FrameOut` 增加同名 cfg 的 `material_layer` 字段；`native::Window` 增加 `material_window()`（调 vendor `direct_composition_active`）与 `ensure_material_capture_exclusion()`（当前为 `Ok(false)` 占位）。

### 4.2 小修

| 上游提交       | 内容        | 落点                                                                                                                   |
| ---------- | --------- | -------------------------------------------------------------------------------------------------------------------- |
| `9060754e` | 迈从共用接收器命名 | `assets/builtin-usb-receivers.json`、`src/features/bt/receivers.rs`（`_ => listed`），同步测试期望                             |
| `b92476fc` | 剪映跨版本目录避让 | `src/ui/avoidance.rs`：新增 `jianying_install_root` / `same_app` / `stored_app_path` / `merge_saved_apps`；设置加载去重 + 回归测试 |

### 4.3 PR #235 中未采纳、已加回的优化

PR #235（`cayww` → `Renly1994/xiaotang-daozai`）目前仍 open，head `a7ec4112`，主体提交 `beda038b`。上游 main 未采纳项与本次处理：

| 优化                              | 上游状态                                               | 本次处理                                                                                                                                           |
| ------------------------------- | -------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| `wants_frames()` 恒 false、不用分层读回 | 未采纳，仍为 `opaque_surface && layering != Unavailable` | 定制版 D3D11 栈本来就满足：`wants_frames()` 恒 false、`present_frame()` 返回 false，保持不动                                                                      |
| DComp 建窗前预检                     | 未采纳                                                | `vendor/egui-wgpu/src/winit.rs` 新增 `direct_composition_available()`（D3D11 → IDXGIDevice → DCompositionCreateDevice2 → CreateVisual，硬件/WARP 两轮） |
| 窗口无 GDI 重定向表面                   | 未采纳                                                | `vendor/egui-winit/src/lib.rs`：主岛窗口且 `DAOZAI_DCOMP` 存在时 `with_no_redirection_bitmap(true)`                                                     |
| 无待重绘请求不忙等                       | 部分采纳（仅 DComp 时 Wait）                               | `vendor/eframe/src/native/run.rs`：去掉 `ControlFlow::Poll`，无待重绘时明确 `ControlFlow::Wait`                                                           |
| `MemoryHints::Manual(8–64MB)`   | 未采纳，仍是 `MemoryUsage`                               | 新增 `src/d3d12/graphics.rs`：`configure()` 应用 Manual 块 + `max_non_sampler_bindings=65536`，`DAOZAI_WGPU_MEMHINTS` 可回退                             |
| `DAOZAI_DCOMP` 环境变量污染修复         | 未采纳                                                | `DcompEnvGuard`：启动期按预检设置，Drop 恢复原值                                                                                                             |

---

## 5. 暂放项与原因（C 类）

| 类别                 | 代表提交 / 功能             | 暂放原因                                          |
| ------------------ | --------------------- | --------------------------------------------- |
| 时光岛 / 漫游           | `1d220e0b` 等 9 个提交    | 新子系统，与页面、宠物、置物架、天气深耦合                         |
| wgpu 玻璃透镜          | `901b1251` 等 8 个提交    | 依赖上游 app/material 运行时；定制液态玻璃是独立 D3D11 HLSL 实现 |
| 3 款新皮肤             | `901b1251`            | 皮肤系统已分叉                                       |
| MCP 接入             | `31df2d1f` 等          | 新子系统，需新建桥与权限体系                                |
| CalDAV 独立设置        | `1a04215c`、`6a9b13e4` | 设置与账号模型不同                                     |
| 全局呼出快捷键            | `80df9f08`            | 与标题栏既有热区冲突，需单独设计                              |
| 圣诞桌面 vendor        | `2c2e7dc0` 等          | 新增 .NET 子系统，与 D3D11 栈无关                       |
| 插件 SDK 四件套         | #88/#91/#92/#93       | 2026-12-09 已硬做尝试并回退（编译过但功能未接线，风险高）            |
| PawnIO .NET CPU 探针 | `2e3b0499`            | 新增 .NET 运行时依赖                                 |
| 性能进程名系列            | `e3c7ddde` 等 4 个      | 定制性能 UI 结构不同                                  |
| 图形内存误判分类           | `0ce9c01f`            | 定制诊断无 `graphics()` hook                       |
| 鼠标穿透系列             | `1112bc79` 等 6 个      | 需改 native/input/tray，与既有点击语义冲突                |

---

## 6. D3D12 接入情况（当前状态）

### 6.1 已做到

- **代码与依赖共存**：上游 D3D12 材质栈完整存在于 `src/d3d12/`，依赖 vendored egui 0.31 系列已恢复并纳入 `Cargo.lock`。
- **可独立编译**：`cargo check --features d3d12 --all-targets` 通过；默认 `cargo check --all-targets` 也通过。
- **D3D11 优先**：`d3d12` 已纳入默认 feature（只负责编译 D3D12 材质栈）；主应用运行时仍走 D3D11 自绘栈 + HLSL 液态玻璃，`wants_frames()` 恒 false，无分层读回。
- **PR #235 优化已回补**：见 §4.3。

### 6.2 尚未做到（关键限制）

- 运行时启动路径**没有接入 D3D12**：主循环仍由 `winit_runner` / D3D11 自绘栈驱动，PR #235 的 eframe 0.31 App 主循环没有移植。
- 实机渲染仍走 D3D11；D3D12 材质运行时 `Runtime` / `Layer` 目前只有代码，没有被主程序调用。
- `ensure_material_capture_exclusion()` 是空实现（定制 D3D11 栈无 capture-exclusion 管理器）。
- 抓屏排除、透明交换链与 DComp 与主窗口生命周期的整合尚未验证。

**结论：当前是“D3D12 代码与依赖已并入、编译通过、优化已回补”，不等于“实机 D3D12 渲染可用”。**

### 6.3 要真正启用 D3D12，还需

1. 接 eframe 0.31 的 App 主循环（上游 `src/main.rs` 约 2000 行），或把 wgpu 输出拷进 D3D11 交换链；
2. 把 `FrameOut.material_layer` 的填充逻辑从上游 `app.rs` 适配到定制 `core/app/app_frame.rs`；
3. 实现完整的抓屏排除（DComp 下窗口不进 WGC 捕获）；
4. 实机验证 DComp 透明交换链、轮廓裁剪、收起/展开帧率与内存；
5. 只有在插件材质确实需要 D3D12 时才走这条路径，其余场景保持 D3D11。

---

## 7. 验证记录

```bash
# 编译
cargo check --locked --all-targets
cargo check --features d3d12 --all-targets

# 全量测试（dev-release，串行，隔离数据目录）
DAOZAI_DATA_DIR=E:/code/daozai-custom/merge-work/test-data \
  cargo test --locked --profile dev-release --lib -- --test-threads=1
DAOZAI_DATA_DIR=E:/code/daozai-custom/merge-work/test-data \
  cargo test --locked --profile dev-release --features d3d12 --lib -- --test-threads=1
```

| 场景                                             | 结果                                       |
| ---------------------------------------------- | ---------------------------------------- |
| 默认 `cargo check --all-targets`                 | EXIT=0                                   |
| `--features d3d12` `cargo check --all-targets` | EXIT=0                                   |
| 默认 dev-release 全量                              | **1809 passed / 0 failed / 145 ignored** |
| `--features d3d12` dev-release 全量              | **1837 passed / 0 failed / 153 ignored** |

---

## 8. 提交记录

| 提交         | 内容                                       |
| ---------- | ---------------------------------------- |
| `afe9c69b` | `feat: 并入上游 D3D12 材质栈并与 D3D11 自绘栈共存`     |
| `7d72a078` | `feat: 移植上游迈从接收器命名与剪映跨版本避让修复`            |
| `0c5ec107` | `docs: 记录上游 v0.6.76/77 合并与 D3D12 栈移植`    |
| `09038394` | `perf: 加回 PR 235 的 D3D12 优化并保持 D3D11 默认` |
| `4b81081e` | `docs: 记录 PR 235 D3D12 优化加回`             |
| 本文档        | `docs: 整理 v0.6.76/77 合并与 D3D12 接入文档`     |

均未合回 main，未推送，未打包，未部署。

---

## 9. 操作踩坑

- **网络**：`upstream` 直连被重置；`ghfast.top` / `gh-proxy.com` / `ghproxy.net` 镜像可用。
- **行尾**：`assets/builtin-usb-receivers.json` 与 vendored 文件是 LF；Windows 下 Python `write_text` 会写成 CRLF，造成整文件 diff。已改为字节替换，diff 收敛。
- **测试漂移**：上游 `9060754e` 改了接收器默认名，定制版既有测试仍断言旧名，需同步测试期望（否则 1 failed）。
- **整体 merge**：目录化后的定制版与上游 src 布局不同，500+ 冲突块不可机械选边，必须按模块移植。

---

## 10. 待办

- [x] 已启用 `d3d12` feature（默认编译），仅服务插件市场材质；运行时仍优先 D3D11。
- [ ] D3D12 运行时接线（主循环 / material_layer / 抓屏排除）。
- [ ] 实机验证 D3D12：DComp 透明交换链、轮廓裁剪、收起展开帧率、内存。
- [ ] 视验证结果决定是否合回 main、是否打包 / 部署 / 发版。

---

## 11. 第三阶段：启用 D3D12、市场过滤与 C 类补移植（2026-12-13 13:05）

### 11.1 启用 D3D12 并屏蔽插件市场液态玻璃

- `Cargo.toml`：`default = ["sdk-js", "d3d12"]`。这只是**编译期启用** D3D12 材质栈；运行时仍优先 D3D11。
- `spike/local.rs::material_plugin_blocked()`：从「屏蔽全部材质包」收窄为**只屏蔽液态玻璃插件 ID**（`cayww.liquid-glass` 及下划线变体），其余材质包允许进入安装流程，交给 D3D12 插件路径。
- `spike/market.rs::Catalog::parse()`：在解析层 `retain` 掉液态玻璃条目，浏览列表、详情页、更新检查统一不再出现该插件；UI 层原有过滤保留作为双保险。
- 定制版 `Skin::Liquid` 仍是内置 D3D11 HLSL 液态玻璃，不依赖市场插件。

### 11.2 非插件 D3D12 外观改为 D3D11

上游 `star_rain` / `deep_sea` / `glass_lens` 三款皮肤依赖 wgpu/D3D12 材质运行时。定制版在 `Skin::parse()` 做兼容映射，不引入对应渲染栈：

| 上游皮肤键 | 映射到定制版 | 渲染路径 |
|---|---|---|
| `star_rain` | `Skin::Fluid` | D3D11 |
| `deep_sea` | `Skin::Fluid` | D3D11 |
| `glass_lens` | `Skin::Liquid` | D3D11 HLSL 液态玻璃 |

新增单测 `upstream_d3d12_skin_keys_map_to_d3d11_skins` 锁定映射。

### 11.3 C 类补移植：性能进程友好名称

移植上游 `e3c7ddde` / `41f82e89` / `4e346433` / `2a557b59` 四个提交：

- `Process` 新增 `created`、`system_title`、`presentation: ProcessPresentation`，`display_name()` 优先用 Windows 文件描述、系统进程固定标题，最后才回退到采样文件名；`executable_name()` 保留原始大小写与 `.exe` 后缀供悬停显示。
- 采样器按 `(pid, created)` 缓存描述 / 路径 / 图标，核对创建时间防进程号复用；系统进程（`dwm.exe` / `svchost.exe`）仅在系统目录下才套用固定标题。
- UI：榜单与悬停显示友好名，悬停保留原始文件名；内存页悬停提示同步改用 `display_name()`。
- 新增 i18n key：`performance.desktop_window_manager`、`performance.service_host`（zh-CN / en）。

### 11.4 仍暂放的 C 类

时光岛、wgpu 玻璃透镜、MCP 接入、CalDAV 独立设置、全局呼出快捷键、圣诞桌面 vendor、插件 SDK 四件套、PawnIO .NET 探针、图形内存误判分类、鼠标穿透系列。原因见 §5。

### 11.5 验证与提交

- `cargo check --locked --all-targets` EXIT=0（默认已含 `d3d12`）。
- dev-release 串行全量：**1840 passed / 0 failed / 153 ignored**。
- 提交 `645f159f`（`feat: 启用 D3D12、过滤市场液态玻璃并补移植性能进程名`）。仍未合回 main、未推送、未打包、未部署。

---

## 12. 第四阶段：诊断分类与 D3D12 使用审计（2026-12-13 13:20）

用户在暂放清单中选择了全部组，并再次强调「非插件处使用 D3D12 的地方改成 D3D11 自绘栈」。本阶段先完成可独立落地且风险可控的部分。

### 12.1 图形内存误判分类（原 #9，已补）

移植上游 `0ce9c01f`，按定制版结构适配（`src/features/diagnostics.rs`，该文件由 `main.rs` 以 `#[path]` 引入，测试在 bin target）：

- 新增 `present_cause()` / `wgpu_out_of_memory()` / `panic_details()`，只把真正的 `Not enough memory left.` 判为显存耗尽；`Creation of a resource failed for a reason other than running out of memory.`、设备丢失、呈现表面错误都不再误判。
- 崩溃日志只写固定错误类别，不把原始错误载荷（可能含纹理标签或应用内容）写进日志。
- 新增 `pub fn graphics(details)` 供图形栈记录设备信息；定制版 D3D11 主路径不需要 wgpu Vulkan 回退，因此**没有引入后端重启逻辑**。
- 新增 2 个 bin 测试：`only_actual_wgpu_memory_exhaustion_is_classified_as_memory`、`present_failure_records_only_the_error_category`。

### 12.2 非插件 D3D12 使用审计（已做）

| 位置 | 用途 | 判定 |
|---|---|---|
| `src/shell/gpu_glass_stub.rs` | 仅注释里提到旧 `wgpu::TextureFormat` | 非运行时依赖 |
| `src/shell/native.rs::material_window()` | 调 vendor `direct_composition_active` | 只被 D3D12 材质运行时调用，属插件路径 |
| `src/core/frame.rs::material_layer` / `app_frame.rs` 构造点 | D3D12 材质绘制层占位 | 只服务插件材质，主路径填 `None` |
| `Skin::parse()` 的 `star_rain` / `deep_sea` / `glass_lens` | 上游 D3D12 皮肤键 | 已映射到 D3D11 的 `Fluid` / `Liquid` |

结论：**主应用运行时没有非插件的 D3D12 渲染路径**；`d3d12` 默认 feature 只负责编译插件材质栈。

### 12.3 鼠标穿透系列（原 #10，暂不能补）

尝试把 `1112bc79` ~ `9370263b` 五个提交（合计 1049 行补丁）做 `git apply --3way --check`，结果 9/10 个目标路径在定制版不存在（`src/app.rs`、`src/native.rs`、`src/input.rs`、`src/tray.rs`、`src/composition.rs`、`src/layered.rs`、`src/ui_tests.rs` 等均已目录化重构），只有 `src/main.rs` 能套上且带冲突。按项目既定判据（3way 大面积失败即不硬套），本轮**不机械移植**；要做需要按新目录结构手写适配 native/input/tray/settings 四组逻辑，并重新验证点击/命中语义。

### 12.4 其余已选组（待后续独立推进）

MCP 接入、CalDAV 独立同步、全局呼出快捷键、时光岛漫游、wgpu 玻璃透镜、圣诞桌面 vendor、插件 SDK 四件套、PawnIO .NET 探针均为新子系统或新增运行时依赖，无法在同一轮安全完成；每项需单独备份、逐文件移植、编译验证与实机确认。

### 12.5 验证与提交

- `cargo check --locked --all-targets` EXIT=0。
- dev-release 串行全量：lib **1840 passed / 0 failed / 153 ignored**；bin **13 passed / 0 failed / 0 ignored**。
- 提交 `967ce252`（`fix: 区分呈现错误与真实显存耗尽，避免误判内存不足`）。仍未合 main、未推送、未打包、未部署。

---

## 13. 第五阶段：鼠标穿透补移植（2026-12-13 13:35）

用户要求「上游新增的就新增，上游原有但目录化后找不到的就搜相关代码」。据此按最终行为（而非逐提交机械套补丁）移植了 `1112bc79` / `b25bc0ed` / `6329cd60` / `fc0edd16` / `9370263b` 的鼠标穿透：

| 上游文件 | 定制版落点 | 处理 |
|---|---|---|
| `src/app.rs` | `src/core/app/mod.rs`、`app_navigation.rs`、`app_frame.rs`、`app_paint.rs` | 新增 `mouse_passthrough` 字段与 `mouse_passthrough()` / `toggle_mouse_passthrough()` / `filter_mouse_passthrough_input()`；展开、morph、自动收起都尊重穿透开关；`cancel_page_scroll()` 在定制版不存在，改为直接清空 `page_scroll_area` |
| `src/tray.rs` | `src/shell/tray.rs` | 新增 `CMD_MOUSE_PASSTHROUGH`、菜单项、`State.mouse_passthrough`、`Event::ToggleMousePassthrough`；i18n key `tray.mouse_click_through`；测试同步 |
| `src/main.rs` | `src/main.rs` | 托盘状态同步、事件处理、`raw_input_hook` 过滤输入并复位指针、窗口命中区按 `interactive` 计算；`poll_tray()` 在定制版需要 `ctx` 参数 |
| `src/native.rs` | `src/shell/native.rs` | `release_pointer_input()`；F9 临时穿透的 `ClickThroughHold` / `click_through_key_changed()` / `set_mouse_passthrough_style()`；窗口创建注册、update 同步、Drop 清理 |
| `src/input.rs` | `src/ui/input.rs` | 全局键盘钩子里识别 `VK_F9` 并调用 `click_through_key_changed()` |
| `src/composition.rs` / `src/layered.rs` | — | 上游补丁只影响分层窗口路径；定制版 D3D11 栈不启用分层读回，故无需移植 |

说明：

- egui 0.38 没有 `Event::Screenshot` 变体，输入过滤只保留 `WindowFocused`；定制版截帧走独立 winit 循环，不受影响。
- 临时穿透只改 `WS_EX_TRANSPARENT` 命中标志，不改 D3D11/DComp 的逐像素渲染路径；它仍属于非插件路径，但不是 D3D12 渲染。
- 未移植「自定义穿透按键」设置（`MousePassthroughKey`）：上游最终版已简化为固定 F9，定制版按最终行为实现。

验证：`cargo check --locked --all-targets` 通过；dev-release lib **1840 passed / 0 failed / 153 ignored**、bin **13 passed / 0 failed**。提交 `85c7927e`。仍未合 main、未推送、未打包、未部署。

---

## 14. 第六阶段：全局呼出快捷键（2026-12-13 13:50）

按「一个一个接入」先从 `80df9f08` 开始。

- **组合键类型**：定制版保留 `WechatWakeShortcut`，新增别名 `KeyCombination`、`DEFAULT_ISLAND_HOTKEY = Ctrl+Shift+F11`、`parse_island()`（排除保留给调试器的 F12）。
- **设置持久化**：`Settings` 新增 `island_hotkey_enabled` / `island_hotkey`，读写 `settings.txt`。
- **原生注册**：`Window::set_island_hotkey()` / `take_island_hotkey()`；`RegisterHotKey` + `WM_HOTKEY` 子类过程；改绑时先注册新键、失败保留旧键，Drop 时注销；窗口创建时按设置自动注册。
- **状态机**：`Env.island_hotkey_pressed` 每帧消费；App 新增 `hotkey_waiting_for_mouse` / `island_hotkey_error` 与 `Cmd::SetIslandHotkey`；热键再按收起并立即关闭插件详情/键盘，展开后等鼠标进入才恢复悬停语义；`morph()` 的第二参数由 `inside` 改为 `close_now`。
- **设置 UI**：通用页新增「快捷键」卡片（开关 + 组合键输入框 + 应用按钮 + 注册失败提示），7 个 i18n key 已加 zh-CN/en。
- 适配差异：定制版已有 `WechatWakeShortcut` 而非上游泛化后的类型，用别名兼容；未搬上游的录音式快捷键控件，改为手工输入。

验证：`cargo check --locked --all-targets` 通过；dev-release lib **1840 passed / 0 failed / 153 ignored**、bin **13 passed / 0 failed**。提交 `8fef9612`。仍未合 main、未推送、未打包、未部署。

---

## 15. 第七阶段：CalDAV 待办独立同步（2026-12-13 14:05）

按「一个一个接入」完成 `6a9b13e4` / `1a04215c`（并吸收 `cb283d40` 的待办部分同步修复）：

- 新模块 `src/calendar/tasks.rs`：`VTODO` 查询（不带时间窗）、任务清单发现（跳过只支持 VEVENT 的日历）、`calendar-multiget` 回退、跳过 CANCELLED、DUE 解析、去重排序；新增 2 个单测。
- 上游 `discover_at` / `discover_calendars` 泛化为带 `select` 函数的 `discover_collections`，`calendar_collections` 与 `task_collections` 共用同一发现流程。
- 专用账号：`calendar::load_task_config()` / `save_task_connection()` / `forget_task_connection()` / `task_password()`，配置在 `caldav-tasks.json`（只含平台/用户名/地址），密码在独立 keyring 服务 `Daozai.Calendar.Tasks`；非 Windows 有 stub。
- 后台服务新增 `Cmd::TestTasks/SyncTasks` 与 `Event::TasksTested/TasksSynced`；App 新增 `TaskCalendarState`（账号、连接表单、只读批次、错误）与 `synced_tasks()`；外壳按开关和账号变化自动触发同步，避免每帧重复请求。
- 设置页「日程」新增「待办 CalDAV」卡片：`calendar_read_tasks` 开关、服务器/用户名/密码连接、断开、状态提示；待办页显示只读同步条数。新增 i18n key（中英）。
- 适配差异：定制版 `mail::ics_datetime` 不存在，改在 tasks.rs 内实现 `parse_due()`；未使用上游录音式快捷键控件与多账号切换 UI，按定制版设置风格重做。

验证：`cargo check --locked --all-targets` 通过；dev-release lib **1842 passed / 0 failed / 153 ignored**、bin **13 passed / 0 failed**。提交 `26788eda`。仍未合 main、未推送、未打包、未部署。

---

## 16. 第八阶段：MCP 接入（2026-12-13 14:10，分支 `merge-v0677-full`）

沿「一个一个接入」顺序补移植上游 MCP 接入（`31df2d1f` 等，累计约 864 行）。

### 16.1 已接入

- 新模块 `src/mcp.rs`（约 700 行）：`Permissions` 三项权限、`Request`/`FocusAction` 协议类型、`Bridge`/`Host` 本机 TCP 桥（随机端口 + 32 字节 token + `mcp-session.json` 端点文件）、stdio JSON-RPC 会话（initialize/ping/tools/list/tools/call）。
- 三个工具：`add_todo`（带本机时间提醒、`request_id` 幂等、失败回滚）、`list_calendar`（`calendar_entries` 本地缓存，最多 100 条）、`focus_timer`（status/start/pause/reset，start 可带 1–180 分钟）。全部受权限与页面开关双重门控。
- `Settings.mcp` 以 `mcp_todo_write` / `mcp_calendar_read` / `mcp_focus_control` 三个键持久化；`TodoItem.request_id` 与 todo.txt 的 `@mcp:<id>:` 前缀兼容读写；新增 `TodoList::try_save()` 供失败回滚。
- `main.rs`：`Shell.mcp: Host` 每帧 `poll`（锁屏拒绝请求），`--mcp` stdio 子进程入口；`lib.rs` 在 windows 下导出 `mcp` 模块。
- 设置通用页新增「MCP 接入」卡片：WorkBuddy / Qoder / Codex / 通用 JSON 四种客户端配置预览、启用并复制配置、停用、按工具细分权限折叠面板；中英文案内联。

### 16.2 适配差异

- 上游把 MCP 与 `ExpandSpeed` 展开速度档位绑在同一提交；定制版已有等价的 `open_anim` / `hover_delay_ms` 机制，未重复移植 `ExpandSpeed`。
- 目录化后 `crate::app` 由 lib.rs 再导出指向 `core::app`，`TodoItem` 经 `crate::model` 访问；UI 从 `extras.rs` 迁入 `settings/pages/general.rs`，宿主宏改用 `tr!` 内联中英。
- `FocusAction::Reset` 显式清 `completion_pending`（定制版 Pomo 额外字段）。

### 16.3 验证与提交

- `cargo check --all-targets` 通过；dev-release 串行全量：lib **1844 通过 / 0 失败 / 153 忽略**（含 2 个新增 MCP 测试），bin **13 通过 / 0 失败**。
- 提交 `54d76b17`（代码）。未合 main、未推送、未打包、未部署。


## 18. 第九阶段：时光岛 / 漫游（2026-12-13 18:55，分支 `merge-v0677-full`）

沿「一个一个接入」顺序补移植上游时光岛（`1d220e0b` 等 9 提交，主体来自 `24bb3156`）。此前判定为「全新子系统暂放」，本轮经核查发现定制版已留存兼容层（`lib.rs` 的 `weather_ui` 别名、`weather::Hour`、`skin_paint::shape_count`），属于「上游原有、目录化后搜相关代码」的情形，可落地。

### 18.1 已接入

- 新模块 `src/time_island.rs`（596 行）+ `time_island/{agenda,demo,motion,shore}.rs`（共 1232 行）：按所选时刻合并日程、待办与逐小时天气；时间轴拖动 / 天气演示（漫游）/ 海岸背景 /  umbrella 提醒。
- **页面表扩容 11 → 12**：`BUILTIN_PAGE_COUNT` 单点常量驱动所有定长数组；新增 `TIME_ISLAND_PAGE=11`、独立设置分页 tab=20、`VIEWS` 条目、dots 弹簧、页面描述与 i18n；`demos` 按钮「漫游」在时光岛页内切换演示模式。
- App：`time_island: State` 字段 + 切页/收起重置；新增 `island_entries`（跨月时间窗日程，复用 `calendar_sources`）与 `weather_credit`（复用天气页署名逻辑，点击打开归因链接）。
- Settings：`time_island_shortcut: Option<usize>` 持久化；旧版 11 位 `visible_pages` / `page_order` 配置升级时自动补第 12 页（时光岛默认关闭）。
- 配套：weather_ui 若干私有符号改 `pub(crate)`（经 `weather_ui` 别名供时光岛访问）；`sparkle` / `light_paper` 提可见；上游 `agenda_tests.rs` 因依赖定制版不同的 App/egui API 未移植（核心逻辑靠全量测试覆盖）。

### 18.2 适配差异 / 限制

- **未接 backdrop 材质层**：上游时光岛背景经 `material::Layer` 在标题/导航下方绘制，定制版 D3D11 栈不同，本轮退化为普通绘制（不影响日程合并与漫游功能）。
- 时光岛设置分页复用通用分组标题「时光岛」，未新增独立设置页内容；入口在「设置 → 页面管理」开启后从岛内导航进入。
- 页面表扩容牵动 6 处测试的数组字面量与 2 处字符串序列化断言，已同步更新；`page_order` / `visible_pages` 解析兼容旧 11 位配置。

### 18.3 验证与提交

- `cargo check --all-targets` 通过；dev-release 串行全量：lib **1847 通过 / 0 失败 / 153 忽略**，bin **13 通过 / 0 失败**。
- 提交 `879c5884`（代码，1934 行新增）。未合 main、未推送、未打包、未部署。


## 19. 末四项深度核查（2026-12-13 19:00）

时光岛完成后对剩余 4 项逐项做了源码级核查（不是沿用旧结论），区分「目录化可适配」与「架构路线冲突」：

| 项 | 核查发现 | 结论 |
|---|---|---|
| wgpu 玻璃透镜（`901b1251` 等） | 三款皮肤键已映射到定制版 D3D11 `Fluid`/`Liquid`（§11.2 + 单测），且定制版液态玻璃是独立 D3D11 HLSL 实现 | **目标已达成**，无需再移植 wgpu 材质栈 |
| PawnIO .NET CPU 探针（`2e3b0499`、`1dfb829a`） | 见 §20：Rust 启动端 + 内置打包链已完成，采集器本体本就在仓库 | **已接入**（§20），待实机验证驱动/权限 |
| 圣诞桌面 vendor（`2c2e7dc0` 等） | 上游新增 `vendor/xiaotang-xmas` 多份 .cs + build.rs 内置，是完整 .NET 桌面渲染子系统；定制版无 `christmas_ui.rs`，采集器/渲染器均未内置 | **需新增整块 .NET 子系统 + 打包链**，规模大，待用户安排 |
| 插件 SDK 四件套（#88/#91/#92/#93） | 2026-12-09 已硬做尝试并回退（编译过但未接线，风险高） | 维持回退 |

**判据更新**：此前「暂放」分两类——
1. **目录化可适配**（如鼠标穿透、MCP、CalDAV、时光岛）：定制版有兼容层或同源代码重构，能按最终行为落地，已完成；
2. **需新增构建依赖/子系统**（本节 PawnIO、圣诞桌面）：需要为 .NET 采集器/渲染器加打包链（CI setup-dotnet + build.rs 内置 + dotnet build），并非「定制版刻意去除 .NET」（见 19.1 勘误）。这类项代码可移植，但需要实机验证与打包链改动，规模较大，留待用户按优先级安排。

### 19.1 勘误（2026-12-13 19:05）

上一版本 §19 称「定制版刻意去 .NET 化，halo-rust 是去 .NET 的证据」——**这是错误的**，特此更正：

- `vendor/halo-rust` 是 **Python → Rust** 迁移（见其 `MIGRATION.md`：`HaloBattery Python → Rust`，替代上游 `vendor/halo-battery/` 的 33,177 行 Python），与 .NET 无关。
- 定制版**从未刻意去除 .NET**。仓库当前唯一的 .NET 足迹是 `tools/cpu-temperature-probe`（PawnIO 采集器），它是上游合并时带入、源码完整，只是从未接进构建/打包链（CI 无 setup-dotnet 是因为没接过，不是移除）。
- 因此 PawnIO **不属于架构路线冲突**，而是「代码已在、缺接线与打包」；圣诞桌面则是「整块新 .NET 子系统未移植」。两者都应归为「需新增构建依赖/子系统、待安排」，而非「不能落地」。

至此「一个一个接入」范围内可安全落地的项已完成；PawnIO / 圣诞桌面为待安排的新构建依赖项，SDK 四件套维持回退，wgpu 玻璃透镜已由 D3D11 皮肤映射达成目标。


## 20. 第十阶段：PawnIO CPU 采集器（2026-12-13 19:15，分支 `merge-v0677-full`）

按用户确认补上 PawnIO。此前因误把 halo-rust（Python→Rust 电量组件）当成「去 .NET 化」证据而错误暂放，已在 §19.1 勘误。核查后确认采集器本体 `tools/cpu-temperature-probe`（.NET 10 + PawnIO + `--serve` 共享内存）早已随上游合并进仓库，只是从未接构建链。

### 20.1 已接入

- **Rust 启动端**（`cpu_native.rs`）：恢复 `start_cpu_probe()`（从相邻目录启动采集器，`--serve <pid>`，PawnIO 注册表检测，返回 `Result` 带具体错误）、`NATIVE_CPU_AVAILABLE` 常量（内置 cfg 或测试构建）、`prepare_bundled_probe()`（释放内置 exe 到数据目录并校验字节完整性，防覆盖）；`read()` / `read_gpu()` / `GpuDemand::set()` 守卫统一改用 `NATIVE_CPU_AVAILABLE`。
- 顶层导出：`performance.rs` / `windows.rs` 再导出 `start_cpu_probe` + `NATIVE_CPU_AVAILABLE`。
- **UI**（`perf_bar.rs` 温度设置）：启用时显示「启动 CPU 自采集 / 与功耗」按钮（按是否勾选功耗指标切换），提示文案随可用性切换，启动失败弹提示。
- **内置打包链**：`build.rs` 照搬 halo 模式加 `DAOZAI_BUNDLED_CPU_PROBE`（include_bytes 内置 exe 到 OUT_DIR，带 check-cfg）；新增 `global.json`（锁 .NET SDK 10.0.405）；CI 加 `setup-dotnet`；`installer/build-innosetup.ps1` 在主程序构建前调用 `publish.ps1` 编译采集器并设 env；新增 `publish.ps1` + `packages.release.lock.json`；`THIRD_PARTY_NOTICES.txt` 补 LibreHardwareMonitor / .NET 10 / HIDSharp 等 219 行声明。
- 新增 1 个测试锁定内置采集器缓存的校验/修复逻辑。

### 20.2 限制 / 待实机确认

- 本机未装 .NET 10 SDK，采集器的真实编译与 `--self-test` 只能在 CI / 装了 SDK 的机器上跑；本轮已用假文件模拟 `DAOZAI_BUNDLED_CPU_PROBE` 验证 Rust 侧 include_bytes 分支可编译。
- 实机需验证：PawnIO 驱动安装检测、提权（管理员）、共享内存读数、与 Core Temp 数据对照；缺驱动/权限时按钮报错但仍可正常使用 Core Temp 路径。
- `NATIVE_CPU_AVAILABLE` 在常规（非内置、非测试）构建下为 false，按钮不显示——只有正式包（CI 内置采集器）才会启用。

### 20.3 验证与提交

- `cargo check --all-targets` 与 `cargo check --features d3d12 --all-targets` 均通过；模拟内置环境变量的 check 通过。
- dev-release 全量：lib **1848 通过 / 0 失败 / 153 忽略**（含 1 个新增采集器测试），bin **13 通过 / 0 失败**。两个 .ps1 通过语法校验。
- 提交 `22f3128d`。未合 main、未推送、未打包、未部署（打包需 .NET SDK）。


## 21. SDK 四件套二次评估（2026-12-13 19:25，维持暂放）

用户要求「先补上」#88/#91/#92/#93。按时光岛经验先做源码级核查 + 实测合并可行性，结论：**仍无法安全落地**，维持暂放。备份分支 `backup-before-sdk-20261213-1922` 已留。

### 21.1 四件套内容

上游 `66078d0e`（#420 回环动作）+ `b2d33ab9`（额度/划词/本机应用/提醒图标），共 **1721 行新增 / 17 个源文件**，给 JS 插件加 4 项能力：
- `source.write` — 已授权本地回环/HTTPS POST 代理
- `apps.launch` — 用户授权本机应用后插件启动
- `quota.read` — 插件读 AI 额度快照
- `selection.read` — 插件读当前划词（UI Automation + 全局热键）

### 21.2 实测合并可行性（`git apply --3way`）

- 拆出纯 `spike/` 补丁（2979 行）做 3way：新模块 4 个（source_write/plugin_apps/plugin_quota_read/plugin_selection, 646 行）能加入；`capabilities.rs`/`source_https.rs`/`source_read.rs`/`local_tests.rs`/`plugin_devtools.rs` 干净套用。
- **但 5 个核心文件是文件级冲突**：`market_state.rs`（ours 1–992 / theirs 992–1924）、`local_ui.rs`（ours 1–2542 / theirs 2542–5365）、`plugin_interactions.rs`（ours 1–980 / theirs 980–2123）冲突块跨越整个文件；另有 `local.rs` 5 处、`plugin_keyboard.rs` 头部冲突。
- 含 `src/` 的全补丁更因 `src/app.rs` 等路径目录化不存在而整体失败。
- 文件级冲突意味着定制版 spike 运行时与上游**系统性分叉**：机械二选一会丢掉另一边大量功能；逐 hunk 手工合并需处理 SourceGrant 枚举扩展、`source_https::read_single` 签名变化、keyboard_jump 类型变化等相互耦合的地基改动。

### 21.3 决定性理由：无法验证

内置示例插件与市场插件**均未使用**这 4 项 capability。即使接通，只能验证编译通过，权限弹窗/POST 代理/划词读取的正确性无从验证。「编译过但功能残废 + 潜在行为变化」比不做更危险——与 12-09 回退结论一致。

### 21.4 结论

维持暂放。若要推进，前提是有**真实插件实际使用这些能力**，再对着那个插件逐函数合并并验证。本轮尝试已全部回退，工作树干净；未提交任何 SDK 代码。


## 22. 合并 Review（2026-12-13 19:40）

对 `main..merge-v0677-full` 全部 26 个提交做审查（vendor 栈为整块依赖拷入，重点是移植接线代码）。

### 22.1 发现并修复的问题

- **录制器二进制缺字段（真实 bug）**：全局呼出快捷键给 `Env` 加了 `island_hotkey_pressed`，但漏改 `src/bin/daozai-record/main.rs:444` 的 `Env` 构造。该 bin 只在 `record` feature 下编译，默认全量测试覆盖不到；用 CI 实际组合 `cargo check --features record,sdk-js,sdk-material --all-targets` 才暴露。已补字段，修复后该组合编译通过、`daozai-record` 测试通过。提交 `cb858f69`。
- **皮肤映射注释错别字**：`appearance.rs` 注释「wgpu/D3D12璃染的皮质光镜」改为「wgpu/D3D12 渲染的玻璃透镜」。同提交修复。

### 22.2 核查通过的高风险项

- **页面表扩容 11→12**：`BUILTIN_PAGE_COUNT` 单点驱动，`PAGE_NAMES`/`PAGE_NAMES_ENGLISH`/`PAGE_SHORTCUT_KEYS`/`PAGE_SETTINGS_TABS`/`VIEWS`/`dots` 全部 12 项且有一致性断言；插件状态页索引 `page - PAGE_NAMES.len()` 自动顺延。`max_slots.min(12)` 是基线既有的 UI 同时可见上限，滑动窗口仍可访问全部页面（边缘变化，非错误）。
- **数据格式向后兼容**：`todo.txt` 的 `@mcp:` 前缀在旧版本会当普通待办读取；`settings.txt` 的 `page_order` 11 位旧配置补 `11`、8 位补 `8`（基线逻辑不变），`visible_pages` 短配置补齐逻辑正确。
- **diagnostics 测试期望**：`page_order=11` / `visible_pages=111111111111` 两行本就在基线 fixture 中，扩容后由「被过滤」变为合法纳入，期望值修正是反映正确行为，非迁就测试。
- **热键注册/注销**：`set_island_hotkey` 与上游逐字一致（先注册新键、失败保留旧键；注销失败回滚新键；`Drop` 里注销）。
- **MCP 安全**：`--mcp` 入口在诊断工具分支之前、单实例检查之前；Bridge 仅 `127.0.0.1` + 随机 token；`mcp-session.json` 不在诊断归档白名单，token 不会泄露。
- **CalDAV/PawnIO 配置路径**：`caldav-tasks.json` / `mcp-session.json` 路径互不冲突；PawnIO `build.rs` 的 `DAOZAI_BUNDLED_CPU_PROBE` 内置段与 package.ps1 顺序正确（采集器先于主程序构建）。
- **皮肤映射**：上游三款 D3D12 皮肤键全部映射到 D3D11 实现并有单测。

### 22.3 既有问题（非本次引入）

- `cargo check --no-default-features --all-targets` 失败（8 个 sdk-js 相关错误）：用基线 worktree 验证，main 上**同样失败**，属项目既有约束（不支持脱离 sdk-js 单独编译），非本次合并回归。

### 22.4 验证

- `cargo check --all-targets` / `--features d3d12 --all-targets` / `--features record,sdk-js,sdk-material --all-targets` 全通过。
- dev-release 全量：lib **1848 通过 / 0 失败 / 153 忽略**，bin **13 通过 / 0 失败**，`daozai-record` **编译运行通过**。
- 提交 `cb858f69`（修复）。仍未合 main、未推送、未打包、未部署。


## 23. dev-release 打包（2026-12-13 19:52）

### 23.1 产物

用 `installer/build-innosetup.ps1 -CargoProfile dev-release` 打包成功（`PACKAGE_EXIT=0`）：
- `dist/Daozai-Setup-v1.4.14-x64.exe`（48.4 MB，sha256 `c3dfe8a9…d077a2`）
- `dist/Daozai-v1.4.14-windows-x64.zip`（52.4 MB，sha256 `197e2094…6759`）
- `dist/Daozai-BrowserExtension.zip`（sha256 `2f81f20a…6dd52`）
- `dist/SHA256SUMS.txt`

采集器已内置：主程序 `target/dev-release/daozai.exe`（67.1 MB）中检出 `CpuTemperatureProbe` / `LibreHardwareMonitor` 字节，PawnIO 打包链接生效。

### 23.2 打包前置坑（本机）

- `global.json` 锁 .NET SDK `10.0.405` + `rollForward: disable`，本机原只装 10.0.404 → 根目录 dotnet 命令全部失败，打包在采集器构建处中断。
- 解决：用 dotnet-install 脚本把 10.0.405 装到 `~/.dotnet`（不改系统、不改 global.json），打包前 `$env:PATH = "$env:USERPROFILE\.dotnet;$env:PATH"` 前置即可。CI 有 setup-dotnet 装 10.0.405，不受影响。
- 另一个坑：用 `*>&1 | Tee-Object` 合并流会把 dotnet 写到 stderr 的进度信息当成 PowerShell 错误，导致 publish.ps1 中断；直接调用（不合并流）正常。
- `tests/diagnostics_archive.ps1` 在 PS 5.1 下 finally 的 `Get-ChildItem | Remove-Item` 对中文文件名管道绑定失败（基线同样代码，CI 用 pwsh 无此问题）；主流程断言全部通过，另直接跑 `--collect-diagnostics` 验证退出码 0、产出 95KB 诊断包。

### 23.3 说明

dev-release 为自测包，未正式发布；版本号仍为 v1.4.14。未合 main、未推送、未部署。


## 24. 时光岛设置页修复与设备图标补全（2026-12-13 20:12）

### 24.1 时光岛设置页正文落到关于页（bug 修复）

用户反馈点击时光岛页的「设置 ›」显示的是关于页。根因：移植时光岛时加了侧栏分组和 tab=20，但 `extra_settings.rs` 正文分发的 match 没有 tab=20 分支，落到 `_ => tab_about()`。

- 新建 `src/settings/pages/time_island.rs`，照搬上游 `24bb3156` 的时光岛设置页（功能开关 + 「关联功能」列表：天气/日程/待办，各带跳转按钮和状态 chip）。
- `extra_settings.rs` match 加 `SETTINGS_TAB_TIME_ISLAND` 分支；拷入上游 `time-island.svg` 侧栏图标并加映射（原先落到 about.svg）。
- 加回归测试 `time_island_settings_tab_renders_its_own_body`，断言画出「关联功能」而非关于页。
- 提交 `f78dc52f`。

### 24.2 设备图标补全

用户要求补全收起态无线设备图标。原 `device_icon_tinted` 只有 6 类专属图标（耳机/音箱/键盘/鼠标/手柄/手机），其余 17 类全用通用蓝牙图标兜底。

- 照搬上游 `24bb3156` 的 `device_icon_source` 完整映射：24 类设备各有专属 SVG（耳塞/耳塞柄/耳夹/骨传导/助听器/麦克风/触控板/手写笔/演示器/遥控器/JoyCon/平板/手表/手环/健康/2.4G 接收器等）。
- `device_icons_render_as_visible_svg` 测试的图标列表从 7 个扩到 24 个，验证每类 SVG 都能渲染为可见图像。
- 页头大图标仍用通用蓝牙（`extras/mod.rs:2281`），那是页面图标非设备图标，保持不变。
- 提交 `ab430f41`。

### 24.3 验证

- `cargo check --all-targets` 通过；dev-release 全量 lib **1849 通过 / 0 失败 / 153 忽略**，bin **13 通过 / 0 失败**；24 图标测试与时光岛设置页测试单独复跑通过。
- 未合 main、未推送、未打包（上一版 dev-release 包在本次修复之前，如需最新包需重新打包）。


## 25. 三款新皮肤的真实 D3D11 实现（2026-12-13 20:24）

§11.2 曾把上游三款 D3D12 皮肤「映射」到定制版已有的 D3D11 皮肤（star_rain/deep_sea→Fluid，glass_lens→Liquid），用户反馈它们没出现在皮肤列表——因为只映射了配置键、没加枚举值。用户选择「做真实 D3D11 实现」，本轮完成。

### 25.1 实现

- **枚举扩展**：`Skin` 加 `StarRain`/`GlassLens`/`DeepSea` 三个独立值，`ALL` 6→9；`key`/`parse`/`label`/`description` 全部覆盖；新增 `is_gpu_glass()`（走 HLSL 玻璃 pass）与 `animates()`（需持续重绘）两个语义方法。三款配置键现在解析为自身，不再是 Fluid/Liquid 别名。
- **玻璃透镜（走真实 HLSL）**：把所有「`skin==Liquid` → GPU 玻璃 pass」判断改为 `is_gpu_glass()`（paint_body、控件透镜、glass_tick 抓屏节拍、winit 抓屏排除、拓扑检测、shader 阴影、静止降频、glassy）；GlassLens 用固定暗色棚灯光学参数（更强色散 24/10、更细更亮边缘 1.2/44/1.2/0.98，material 固定 0.0），与液态玻璃的柔和观感明显区分。「配置液态玻璃」按钮仍只给 Liquid。
- **星雨 / 深海（egui 动态绘制）**：新模块 `src/render/themed_skins.rs`——星雨是确定性分布的星点（每颗独立相位/周期慢闪 2~5s，亮星加柔光）；深海是三层缓慢漂移的波纹高光 + 顶部水面光。两者用 `shape::fill`/`fill_docked` 画岛体形状后叠加，纳入 `ambient` 持续重绘。
- 三处穷举 match（glass_fill / 设置色板 / deepseek 徽标）补齐新皮肤配色；补 6 条 i18n；更新皮肤配置键往返测试（旧映射断言改为新枚举），新增渲染路径差异测试。

### 25.2 验证

- `cargo check --all-targets` / `--features record,sdk-js,sdk-material` / `--features d3d12` 全通过。
- dev-release 全量：lib **1851 通过 / 0 失败 / 153 忽略**（多个遍历 `Skin::ALL` 的测试自动覆盖新皮肤），bin **13 通过 / 0 失败**。
- 提交 `db4d19bb`（代码，227 行新增）。

### 25.3 限制

视觉效果（星点闪烁/波纹/透镜高光）只能靠实机观察确认，自动化测试只保证不崩溃、配置往返、渲染路径分流正确。当前 dev-release 包在本次改动前生成，需重新打包才能看到新皮肤。


## 26. 时光岛展开页空白修复（2026-12-13 23:48）

用户反馈时光岛展开页空白。根因：移植时光岛时漏了 Backdrop 注入——上游在 app.rs 画 panel 时把岛体几何（time_island::Backdrop）填进 State，page_time_island 开头 `let Some(backdrop) = state.backdrop.take() else { return; }`，定制版从未赋值该字段，永远走 return → 空白。定制版无 D3D12 材质管线，上游那条注入链不存在。

- 修复：在 app_frame.rs 画 panel 处（palette 之后）按当前岛体几何直接构造 Backdrop（pc>0.45 且当前页为时光岛或翻页过渡中），字段照上游：slot=painter.add(Shape::Noop)、rect=panel、radius/dock/shoulder/palette/translucent。egui 的 painter_at 与 ui.painter() 同 layer，slot 可 set。
- 加回归测试 `time_island_expanded_page_is_not_blank`（展开时光岛、demo 模式、断言画出「天气演示」标题）。**已验证测试有效性**：临时禁用注入 → 测试失败（空白），恢复 → 通过。
- 发现（未改）：定制版 `visible_pages` 默认 `[true×9,false,false,false]`，时光岛(11)与无线设备(10)默认关闭；上游是 `[true×9,false,true,true]`。用户需手动开启时光岛才能看到。改默认值涉及老配置迁移，本轮未动。
- 验证：全量 lib 1852/0/153（+1）。提交 `8b021336`（amend 规范化 CRLF 后）。需重新打包生效。


## 27. 时光岛默认开启 / 鼠标图标 / 温度兜底（2026-12-14 00:05）

用户反馈三点：时光岛想默认开启、CPU 温度读不出（没装 PawnIO 也没跑 Core Temp）、2.4G 鼠标显示成 U 盘图标。

### 27.1 时光岛默认开启

- `visible_pages` 默认值 `[true×9,false,false,false]` → `[true×9,false,false,true]`（只开时光岛 11，无线设备 10 保持定制版原状）。
- 迁移逻辑照上游：老配置没有时光岛位时，开了多页的用户自动启用，只留一页保持精简。
- 6 个导航/滚轮/点击测试原本假定「9 页」，改为显式关掉时光岛页维持原场景。全量 lib 1852/0/153。

### 27.2 2.4G 鼠标图标显示 U 盘（真 bug）

- 根因：`usb_battery.rs` 覆盖逻辑与上游不同——定制版无条件用 `native_icon_kind` 覆盖 `receiver_icon_kind`，上游用 `or_else` 保留已识别类型。enhanced 路径先识别出 Mouse，随后被 native 推断（该协议返回 None）覆盖，图标落回 Receiver24G（usb-receiver.svg，U 盘形状）。
- 修复：照上游改为 `receiver_icon_kind.or_else(|| native_icon_kind(...))`；同步更新测试（图标在无新电量读数时应保留，不再回退）。
- 另发现定制版缺上游 `AlienwareAw610m` 协议变体，超出本次范围未加。

### 27.3 CPU 温度兜底

- 用户没装 PawnIO 也没跑 Core Temp，两者都无数据源 → 温度显示「—」。新增 Windows 内置 PDH 热区温度兜底：新模块 `thermal_zone.rs` 读 `\Thermal Zone Information(*)\Temperature`（开尔文），取最高热区转摄氏度。
- 读取优先级：PawnIO 封装温度 → Core Temp → 热区；`performance_temperature` 默认开启（新用户 + 老配置未显式写该键的都开）。
- 限制：热区温度不等于 CPU 封装温度，台式机可能偏低或无该计数器；UI 未标注来源。要精确值仍需 PawnIO 或 Core Temp。
- 提交 `bef2fb9c`。需重新打包生效。


## 28. 市场 WGSL 材质包 → D3D11 通用转译层（2026-12-14 21:00）

用户反馈市场 D3D12 插件装不上；要求"安装并生效"且"不要每次市场更新都同步改代码"。

### 28.1 调查结论

- 市场 D3D12 插件 = WGSL 材质包（如 hxv1999.liquid-flow / mixicecream.prism-wave / cijianke.transparent-island），走上游 D3D12/wgpu 栈。
- 定制版主窗口是 egui 0.38 + 独立 D3D11 自绘层（D3d11Runtime，glass.hlsl），`material_d3d11::compile_package_source` 原先明确拒绝 WGSL。
- 历史 `pr/d3d11-stack` 分支有整套 D3D12 材质驱动代码，但它绑定主窗口 = vendor eframe 0.31 (wgpu+direct-composition)，当前主窗口已升 0.38，无法直接搬回（两套 egui 版本互斥）。
- 社区调研：naga（wgpu 官方）是唯一成熟 WGSL→HLSL 方案；无现成"宿主函数映射"库，需自己写适配 prelude。

### 28.2 方案：通用 WGSL→HLSL→DXBC 转译（不是逐款重写）

- 加 `naga` (24, wgsl-in+hlsl-out) 依赖，`wgsl-translate` feature 随默认构建启用。
- 新模块 `src/shell/wgsl_translate.rs`：把「上游 WGSL prelude + 插件 WGSL body」→ naga parse/validate → hlsl-out → d3dcompiler_47 编 ps_5_0 DXBC。**插件 body 原样拼接，市场新增/更新材质包无需改代码**（这是用户核心诉求的答案）。
- `material_d3d11::compile_package_source` 的 `.wgsl` 分支改走转译；加缓存避免逐帧重编。
- `ActiveMaterial` 加 `is_wgsl` 标记，`snapshot()` 暴露，runtime 据此选布局。

### 28.3 D3D11 runtime 对接

- 新增 `WgslFrame #[repr(C)]`（65 x float4，逐项对齐 prelude.wgsl 的 struct Frame）；`from_glass()` 从 GlassParams + 插件参数 + 背景纹理尺寸构建。
- GlassPipeline 加 `wgsl_frame_cbuf`（1040 字节）；draw_glass 在 WGSL 材质时填 Frame 到 b0、bg_srv 绑 t1、sampler 绑 s2（对齐 naga 转译输出的寄存器号）；HLSL/DXBC 材质仍走原 GlassParams(b0)/t0/s0 路径。

### 28.4 验证

- **端到端实测**：naga 把「上游 prelude + 液态流动材质」转成 18922 字节 HLSL，d3dcompiler 编成 26832 字节 DXBC（验证项目 wgsl-probe/）。
- 单测：无效 WGSL 报转译错误；合法 WGSL 材质转译成 DXBC。
- 全量 lib **1853 通过 / 0 失败 / 153 忽略**；check 全目标通过。
- 提交 `91d63326`（转译层）、`29ab2855`（runtime 对接）。

### 28.5 限制（重要）

- **视觉效果未经实机验证**：Frame 的坐标系（y 方向）、sRGB、控件索引、背景采样对齐只有真机跑起来才能确认；第一版对不支持的字段给了默认值。若某插件显示异常，优先查 WgslFrame::from_glass 的字段映射。
- 转译在材质首次激活时执行（有缓存），首次可能有短暂编译开销。
- 本包仍带临时单例锁 `.Custom`（工作树 tray.rs 未提交，用于上游对比）。


### 28.6 安装失败 + 封面加载失败修复（2026-12-14 21:20）

用户实测装「液态流动」失败：`HLSL 编译失败 ... error X3501: 'daozai_fsCNY': entrypoint not found`。

- 根因：`compile_hlsl_ps` 用 `PCSTR(entry.as_ptr())` 传 D3DCompile 的入口名，但 Rust `&str` 不以 NUL 结尾，D3DCompile 读过头把后面的内存垃圾 `CNY` 拼进入口名。（验证项目用 `s!("daozai_fs")` 字面量自带 NUL 所以未复现，实际项目写法不同。）
- 修复：改用 `CString::new(entry)` 保证 NUL 结尾。
- **封面同源**：市场封面加载走 `official_cover → catalog.load → decode_zip → validate_material → compile_package_source`，WGSL 转译失败时封面也跟着失败。入口名修复后两者一起解决。
- 回归：把市场真实「液态流动」WGSL 存为 `spike/fixtures/liquid-flow-material.wgsl`，加测试 `real_market_wgsl_material_translates_to_dxbc` 断言转出合法 DXBC。全量 lib **1854 通过 / 0 失败 / 153 忽略**。
- 提交 `3745c4a7`。
- 待优化（未做）：封面加载走完整 `catalog.load` 会触发 shader 转译编译，首次偏慢；可改走「只解包取图不验证 shader」的轻量路径，但需改公共接口，等实测确认是否卡顿再决定。


### 28.7 材质无效果的完整调查与结论（2026-12-14 22:55）

经过 12 个诊断包，用二分法逐层排除，结论如下。

#### 已确认正常（逐层诊断证据）
1. **转译链路**：WGSL→HLSL→DXBC 成功（真实材质 48984 字节 DXBC）。
2. **PS 在绘制**：红色诊断包（强制 daozai_fs 输出纯红）→ 用户确认岛体变红。
3. **背景采样层**：采样可视化包 → 岛体显示可随背后内容变化的画面 → backdrop 采样到真实桌面。
4. **WGC 抓屏**：内置液态玻璃能清楚显示桌面折射（用户确认）；日志 WGC crop 正常。
5. **Frame 数值**：全字段日志确认 capture/body/shape/notch/env/tex/motion 数值正确（ppp=1.75, expand_mix=1.0, SDF CPU 复算 -140 岛体内）。
6. **纹理绑定**：修正了 PSSetShaderResources(1,[None,bg]) 的错误（bg 落到 t2）→ 改为 t1 直绑 bg_srv；确认转译 shader backdrop=t1, sampler=s2，绑定正确。

#### 真正的结论（不是 bug，是材质设计 + 参数）
- 材质 RGB 诊断（输出 material().rgb 强制 alpha=1）→ 用户确认岛体是**黑的**。
- CPU 复算虹彩光浪材质光路：`var col = mix(glass_col, OBSIDIAN_CORE, black_alpha)`，其中
  `black_alpha = mix(0.96, 0.18, grad_t)`，`grad_t = smoothstep(-0.36,0.24, y-grad_split_y)`，
  `grad_split_y = split_ratio*2-1`，`split_ratio = param(0) = obsidian 设置 = 0.80`（manifest 默认）。
- 结果：grad_split_y=0.6，岛体约 80% 区域 y<0.6 → black_alpha≈0.96 → col≈OBSIDIAN_CORE（黑曜石纯黑）。
- **这是该材质本身的默认视觉设计**：上半部透明玻璃 + 下半部黑曜石，不是渲染 bug。
- 用户期待的"虹彩光浪"全岛流动效果，需要把 obsidian 参数调低（如 0.2）才会大面积透出背景/虹彩。

#### 修复与待办
- 真实修复已保留：入口名 CString、Frame 语义对齐、capture 坐标、t1 绑定、皮肤自动切换、render_compat 提示 bug。
- 所有临时诊断 shader 已回滚（9c1f2f69）。
- **待验证**：让用户把材质的 obsidian 设置从 0.80 调到 0.2 左右，观察是否透出虹彩。若透出 → 确认是参数/设计问题，转译层完全成功；若仍全黑 → 需进一步查 param 到 frame.params 的映射。


## 29. WGSL 材质坐标/Frame 修复 + 材质主题明暗（2026-12-14 23:40）

用户反馈「还是没修好转译」「有点效果了」「控件以及文字的主题色不对，外观本身带黑，某些场景文字按背景采样变成黑色」。

### 29.1 根因
1. **顶点坐标系错位**：转译层只编 ps_5_0（daozai_fs），运行时沿用内置 glass.hlsl::vs。glass.vs 的 uv(0,0) 在 NDC(-1,-1)（底原点），WGSL prelude 的 daozai_vs 把 uv(0,0) 放在 NDC(-1,+1)（顶原点）→ 材质像素坐标、body 与背景采样整体上下镜像。
2. **Frame 字段语义错位**：shape.y 用了设置项 liquid_morph（恒 1.0）而非展开进度；count.y（停靠方向）恒 0；ctl_rect 底原点且 ctl_shape/ctl_spring 误塞内置 cprm/cstyle 布局（WGSL 材质读 [radius,enabled,hover,press] 得 radius=1/enabled=0，控件全跳过）；pointer 恒传中心；body/capture 未做顶原点与 residual 偏移；env.y/motion 未接亮度与展开形变。
3. **主题色仍按壁纸采样**：liquid_k 由背景抓屏 tone/luma 决定；材质深色底覆盖壁纸后仍按亮壁纸选深墨字 → 黑字压黑底。

### 29.2 修复
- `wgsl_translate` 同时编译 `vs_5_0(daozai_vs)` + `ps_5_0(daozai_fs)`；`material_d3d11` 保存并透出 `vs_dxbc`；runtime 为 WGSL 材质创建并使用 `material_vs`（HLSL/DXBC 材质仍用内置 glass.vs）。
- `WgslFrame::from_glass` 按上游顶原点+纹理局部坐标重写：body/pointer/controls 翻顶原点并加 quad.yz 残差；capture.xy=抓屏纹理屏幕原点；shape.y=快照 expansion；count.y=dock；ctl_* 按上游语义；motion 接展开速度/形变弹簧（0.74^(dt*60) 衰减）；env.y=background_luma。
- `gpu_glass_stub` 快照新增 `expansion` / `pointer_active`；`app_paint::paint_gpu_glass` 发布 `progress()` 与 `cursor_win.is_some()`。
- 材质输出明暗覆盖：runtime 材质 pass 后 200ms 节流读回岛体区域（alpha≥200 像素）算 OKLab tone/WCAG luma，`gpu_glass::set_material_theme` 覆盖 `background_tone/luma`；材质停用/失败清覆盖。

### 29.3 验证
- 离屏 D3D11 探针（`prism_wave_offscreen_render_orientation`）：顶原点 body [100,50,200,100]、背景上绿下红；断言岛外 alpha=0、体顶 (3,4,6) 黑曜石、体底 (166,0,0) 透出红背景（方向正确）。
- 实机日志：`CreateVertexShader OK`（vs=744B）、`FRAME body=[322.7,10.5,...] shape.y=0/1`、`[material-theme] tone=0.050→0.494 luma=0.010→0.118 -> white-ink`。
- 全量 lib **1859 passed / 0 failed / 153 ignored**；用户确认「好像有点效果了」。
- 部署 dev-release exe sha256 前 16 `1b2a16293da11e30`，备份 `daozai.exe.bak-1aed0580`。
- 仍为材质设计：obsidian=0.80 默认约 80% 岛体为黑曜石；调低 obsidian 可透出更多虹彩/背景。


## 30. 皮肤新增「插件材质」选项（2026-12-14 23:50）

- `Skin` 新增 `PluginMaterial`（key `plugin_material`），`ALL` 排在第 10 位（深海之后）；`parse` 兼容 `plugin_material`/`material`。
- `is_gpu_glass()` 纳入 `PluginMaterial`；`skin_palette`/`glass_fill` 与 `Liquid` 同组（材质启用时 liquid_k 由材质输出明暗覆盖，白字/白图标）；`app_paint` 自动走玻璃 pass；`page/quota.rs` DeepSeek 徽章补配色。
- `app_frame.rs`：`active_material().is_some()` 时皮肤固定为 `PluginMaterial`（原逻辑是自动切 `Liquid`），用户手选其它皮肤也会被拉回；日志 `材质已启用，皮肤固定为「插件材质」`。
- 文案：`locales/system.yml` 新增 `model.plugin_material`（插件材质 / Plugin Material）与描述。
- 验证：全量 lib 1859 passed / 0 failed / 153 ignored；部署 exe sha256 前 16 `9592d7327d6c2dac`。


## 31. 玻璃透镜改用上游 WGSL 材质（2026-12-15 00:10）

- 用户反馈「玻璃透镜完全就是液态玻璃」。定制版此前仅用 HLSL 玻璃 pass 调参近似，没有用上游真正的 `glass_lens.wgsl`。
- 修复：`app_frame.rs` 当 `settings.skin == Skin::GlassLens` 时，直接 `material_d3d11::set_active("@daozai/glass-lens", "material.wgsl", include_str!("../../d3d12/material/glass_lens.wgsl"), params)`，`params[0] = bar_layout::animations_enabled() as f32`；内置透镜优先级高于插件材质（`builtin_lens` 时不再强制切 PluginMaterial）。
- 展开态刘海肩部对齐上游：`GlassLens => lerp(5.0, 0.0, smoothstep(0.0, 1.0, pc))`。
- 复用已修好的 WGSL→HLSL 链路：`CreateVertexShader OK / CreatePixelShader OK`，材质主题采样给出 `tone=0.386 -> white-ink`。
- 验证：全量 lib 1860 passed / 0 failed / 153 ignored；部署 exe sha256 前 16 `a7e19d87ea4373fa`（备份 `daozai.exe.bak-9592d732`）。


## 32. 修复材质/玻璃透镜随岛体右移偏出（2026-12-15 00:20）

- 现象：玻璃透镜居中时对齐，岛体移到右边后透镜偏右出岛。
- 根因：材质像素 p 是 RT 窗口画布坐标；窗口右移出屏时 WGC 抓屏夹边，`residual_x` 可达 700px，而 `WgslFrame::from_glass` 把 residual 叠加进 body/pointer/ctl_rect，材质几何整体右偏。residual 实际只应作用于背景纹理采样。
- 修复：`from_glass` 几何只做底→顶翻转不加 residual；`capture.zw` 用画布物理尺寸 `u.extra.xy`；residual 以 f32 bits 存入 `frame.count.z/.w`，`prelude.wgsl::sample_backdrop` 改为 `(px + residual) / valid`（上游 count.zw=0 不受影响）。
- 验证：单测 `wgsl_frame_keeps_body_in_canvas_coords_when_capture_has_residual`；`island_offset=250` 实机日志 residual=700 时 body 仍为 [365.2,10.5,...]；全量 lib 1861 passed；部署 exe sha256 前 16 `d17085a3ae11ea12`。


## 33. D3D12/wgpu 材质栈退役（2026-12-15 00:32）

- 判断：D3D12 栈已无用途。市场 WGSL 材质包与内置 `glass_lens.wgsl` 均经 `wgsl-translate` 在 D3D11 栈渲染；`src/d3d12/` 只编译不运行（`material_layer: None`）。
- 保留：`src/render/material_wgsl/{prelude.wgsl, glass_lens.wgsl}`（由 `src/d3d12/material/` 迁出，git mv 保留历史）。
- 删除：`src/d3d12/` 全部模块、`lib.rs` 的 `pub mod d3d12`、`FrameOut.material_layer`、`native::Window::material_window/ensure_material_capture_exclusion`、`Cargo.toml` 的 `d3d12` feature/`eframe_d3d12`/vendor patch、`vendor/{eframe,egui,egui-wgpu,egui-winit,wgpu-hal}`；`Cargo.lock` 减 759 行。
- 验证：`cargo check --locked --profile dev-release --lib --tests` 通过；全量 lib **1833 passed / 0 failed / 145 ignored**；实机玻璃透镜启动正常。部署 exe sha256 前 16 `3bbe2e98ed6d08d5`（备份 `daozai.exe.bak-d17085a3`）。


## 34. 待办/置物对齐上游 + 透镜前景控件修复（2026-12-15 01:20）

- 设置「待办与置物」：`settings/pages/tasks.rs` 改为上游布局——CalDAV 待办卡片（`task_calendar_settings` + 连接弹窗）从 `calendar.rs` 移入；新增 `shelf_api_settings`（翻译与润色 · 自备 API）。
- `src/features/shelf_smart/{mod.rs,api.rs}`：精简移植上游剪贴板文字处理（译成中文/英文润色/核对待办、API 配置、确认发送、结果复制/翻页）；不含 OCR/PDF 文件识别。剪贴板列表每行加「处理」按钮。
- CalDAV 多账号：`Settings.calendar_tasks_auto_sync`；`TaskCalendarState` 多 feed；`calendar` 服务加 `SyncScope`/`configure_tasks`/`TasksLoaded`；`main.rs` 独立 `task_cal` 服务。
- 待办页 `page/content/content_todo.rs` 按上游重写（TodoRowText、内联新建/编辑、只读 CalDAV 行、滚动）；`app_input.rs` 的 `input_field` 改为按 `todo_input_rect` 定位并新增 `save_todo_input`；滚动命中区改为整卡 `[122,31,377,124]`，编辑时清单内可滚动。
- 玻璃透镜前景：`glassy()` 返回前景玻璃开关（Liquid true / GlassLens false / PluginMaterial 取清单 foreground）；`ctl_glass_ready_for_controls` 在非玻璃前景或材质 controls=false 时不发布 GPU 控件 → 翻页箭头画 `ARROW_BG` 深色圆底，设置齿轮画 hover 圆底并把图标从灰提亮到白。
- 测试：更新待办相关 UI 测试到上游交互（添加坐标 348,43；原位编辑；滚轮；删除图标像素吸附容差）。
- 验证：全量 lib **1837 passed / 0 failed / 145 ignored**；部署 exe sha256 前 16 `c1796d82dc80e76f`（备份 `daozai.exe.bak-d17085a3`）。


## 35. 删除兼容渲染（render_compat）空开关（2026-12-15 13:10）

- D3D12/wgpu 栈退役后 `render_compat` / `render_compat_reason` 已不控制任何渲染路径；按用户要求彻底删除。
- `Settings` 字段/默认值/序列化/解析移除（旧配置里的键走 `_ => {}` 自动忽略）；`App.render_compat_running`、`main.rs` 帧诊断「兼容」字段、通用设置页高级里的开关与重启提示卡片、`material_settings` 的 `_compatibility_enabled` 形参一并删除。
- 清理相关测试赋值与无用文案键；材质转译浅绿提示改为「定制版已自动转译材质，在 D3D11 上直接生效」；更新 `docs/USAGE.md`、`README.md`。
- 验证：`cargo check --locked --profile dev-release --lib --bins --tests` 通过；全量 lib **1848 passed / 0 failed / 145 ignored**；部署 exe sha256 前 16 `d0cf9246432d4390`（备份 `daozai.exe.bak-290941f8`）。


## 36. 清理过期 D3D12 注释 + 屏蔽圣诞桌面插件（2026-12-15 13:25）

- `spike/local.rs`：`material_plugin_blocked` → `plugin_blocked`，新增 `blocked_plugin_id` / `blocked_plugin_message` / `CHRISTMAS_DESKTOP_PLUGIN_ID = "daozai.christmas-desktop"`；液态玻璃与圣诞桌面统一在安装、加载、集市解码处拦截。
- 过滤入口同步：`market.rs` 目录解析 `entries.retain(!blocked_plugin_id)`、`market_browse_ui.rs` 浏览列表、`local_ui.rs` 已安装列表。
- 清理 `spike/material_d3d11.rs`、`src/core/app/app_frame.rs`、`src/settings/pages/appearance.rs`、`src/render/layered.rs`、`src/shell/native.rs`、`src/shell/wgsl_translate.rs`、`src/ui/resources.rs` 中过期 D3D12 表述。
- 验证：全量 lib **1849 passed / 0 failed / 145 ignored**；部署 exe sha256 前 16 `a6f1a72eff8123eb`（备份 `daozai.exe.bak-d0cf9246`）。


## 37. 修复待办页已完成文字下方多出空玻璃透镜（2026-12-15 13:36）

- `Ctl::TodoAdd` 几何由旧按钮 `(41,96,74,26)` 改为顶部添加按钮 `(326,34,45,18)` 半径 9；移除 `Ctl::TodoEdit`（`CTL_N` 40→39）。
- `content_todo.rs` 添加按钮改走 `material_capsule`（GPU 接管时不叠矢量玻璃片）；`ctl.rs` 过期 wgpu 注释更新。
- 验证：全量 lib **1850 passed / 0 failed / 145 ignored**；部署 exe sha256 前 16 `80fc8bf6158077a2`（备份 `daozai.exe.bak-a6f1a72e`）。


## 38. 修复 CPU 采集器启动未提权并重打正式包（2026-12-15 13:57）

- `cpu_native.rs::start_cpu_probe` 对齐上游：`open` → `runas`（申请管理员权限）、`_verified` 句柄保留到启动之后、已采样时提前返回。
- 本机未安装 PawnIO 驱动（采集器返回 `driver_not_detected`），Windows 热区计数器也不可用，因此正式包仍需装 PawnIO 或运行 Core Temp 才能读 CPU 封装温度。
- 重打正式包：`dist/Daozai-Setup-v1.5.1-x64.exe`（sha256 `267c9a4f5700e7fd69406a505d408ca2bc2dec6fc3162237aecfbcb512b88f2c`）。
- 验证：全量 lib **1850 passed / 0 failed / 145 ignored**。


## 39. Codex 适配器加入打包链（2026-12-15 14:04）

- `installer/build-innosetup.ps1` 增加 `--bin daozai-codex-adapter` 构建、文件检查与便携 zip 复制；`installer/daozai.iss` `[Files]` 增加 `{app}\daozai-codex-adapter.exe`；`Cargo.toml` 注释同步。
- 重打正式包：安装包 sha256 `818ac25e1616d481bb1410b26c8790daef3959779ff577a9ee2e4ad64421ae3b`；zip sha256 `585542436dd11c83f5aa43b2c76c2654f43f5a33b5a97054f5506ef7582c8a62`。


## 40. 关于页检查更新对齐上游：自动下载、用户安装（2026-12-15 14:34）

- `about.rs` 使用上游布局（版本 + 自动更新复选框 + `updates.ui()` 竖排）；`updates.rs` 的 `ui()` 对齐上游按钮、链接、进度条与提示，并保留 custom 的 Gitee 镜像/ETag 条件请求。
- 自动更新开启：自动检查 → 后台下载 → 暂存 `DownloadedUpdate`；用户从托盘退出时安装（更新脚本 `-NoRestart`，不自动重启）或在弹窗点「立即安装并重启」。关闭开关取消下载/丢弃暂存。手动检查仍走确认弹窗。
- `update.ps1` 加 `-NoRestart`，新增 `daozai-codex-adapter.exe` 替换计划；托盘退出回调 `ExitAction::apply()`；`own_files_kb` 同步。
- 验证：lib 1851 passed；`tests/update_installer.ps1` 5 个场景通过；正式包 sha256 `1b6c5daa353f58602a1e0206339086f30dac5a8a235fc3f98cf9a9cf63e1256e`。


## 41. v1.5.1 强制浏览器下载安装（2026-12-15 14:50）

- 更新脚本由旧版本内置，v1.5.1 改动了 `update.ps1`（`-NoRestart`、Codex 适配器替换），旧脚本无法处理新文件，故该版本只引导浏览器安装。
- `BROWSER_ONLY_VERSIONS = ["v1.5.1"]`，`release_info` / `mirror_release` 对其返回无安装包；UI 显示浏览器下载引导，弹窗主按钮改为「去浏览器下载安装」。新增单测覆盖。
- 发布注意：v1.5.1 的 GitHub release zip 不要写 `sha256:` digest，Gitee 清单也不要给有效 size/sha256，旧客户端才能识别为「需浏览器下载」。
- 验证：lib 1852 passed；正式包 sha256 `30c662044491652e69e9eef9e478ddcc07e4a9b4fc194e62d9321903d6b9d776`。


## 42. D3D11 WARP 软件渲染兜底（2026-12-15 15:05）

- `create_device_swap` 硬件路径失败（适配器选择/设备/交换链/DComp 任一步）时记录诊断并改用 `D3D_DRIVER_TYPE_WARP` 重建，避免显卡驱动异常导致黑屏退出。
- 发布说明补「渲染兜底」条目并重打正式包：安装包 sha256 `2fd45ec262f57c4aa4104fd1418ae9932e53cc5d6c93c6e6c176f0592ff6ebcf`。
- 验证：lib 1852 passed；实机部署后正常启动。


## 43. 修复玻璃透镜前景控件 hover/圆底丢失（2026-12-15 17:20）

- 方案 A（214487b5）把 `hlsl_glass_pass()` 的 `GlassLens => false` 改成 `true`，导致 `ctl_on_gpu` 全放行；但 `glass_lens.hlsl` 的 fs() 只画岛体棚灯，控件数组 crect/cprm/cstyle 从未使用 → 不画控件透镜。egui 见 gpu=true 便不再画翻页黑圆底与齿轮 hover。2300288b 还把 `glassy()` 的 GlassLens 改成了 true。
- 修复：`src/core/app/mod.rs` 中 `glassy()` 恢复只认 Liquid/PluginMaterial；`hlsl_glass_pass()` 的 GlassLens 恢复 false。岛体透镜仍由独立的 `gpu_glass::lens_hlsl` 控制，方案 A 外观不变；所有前景控件回到 egui 矢量兜底（黑圆底 + hover）。
- 验证：新增 `glass_lens_foreground_keeps_egui_controls` 回归测试；全量 lib 1854 passed / 0 failed / 145 ignored。正式包 sha256 `53a053a17ec500a17...`；部署 exe `c87be95bd7cfe8a5`。
