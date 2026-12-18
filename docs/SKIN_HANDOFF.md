# 皮肤开发交接文档（2026-12-18 02:40）

> 供接手 agent 继续做岛仔皮肤。项目根目录 `E:\code\daozai-custom`（v1.5.2，`main`）。  
> 用户真正的定制仓库是这里；`E:\code\xiaotang-daozai-d3d11-pr` 是上游 PR 分支仓库，**不要动**。  
> 开工前加载 `daozai-custom-build` skill；其 `scripts/locate_project.py` 已修好，会正确指向本仓库。

## 1. 当前状态

- 当前所有改动**未提交**（`git status` 见本文末尾清单）。
- 最后全量测试：`cargo test --locked --profile dev-release --lib --features record -- --test-threads=1` → **2031 passed / 0 failed / 155 ignored**。
- 用户偏好：不主动生成预览图（除非明确要求截图）；改完按惯例构建 dev-release 并替换安装目录 exe；汇报时给 sha256 前 16 与 PID。

## 2. 皮肤清单（`src/core/model/appearance.rs::Skin::ALL`，18 项 = 17 个可选 + 材质占位）

| Skin                   | key                 | 渲染路径                                   | 调色板                      | animates  | is_gpu_glass |
| ---------------------- | ------------------- | -------------------------------------- | ------------------------ | --------- | ------------ |
| Classic                | classic             | egui 纯黑                                | 无                        | 否         | 否            |
| Cream                  | cream               | egui 暖白                                | CREAM                    | 否         | 否            |
| GlassLight / GlassDark | glass_light / glass | egui + 系统模糊                            | GLASS_LIGHT / GLASS_DARK | 否         | 否            |
| Fluid（悬浮云）             | fluid               | egui 顶点网格                              | 无                        | 是         | 否            |
| Liquid（液态玻璃）           | liquid_glass        | HLSL `glass.hlsl`                      | 按 liquid_k 明暗自适应         | 否（自身形态动画） | 是            |
| StarRain（星雨）           | star_rain           | egui 粒子叠加                              | 无                        | 是         | 否            |
| GlassLens（玻璃透镜）        | glass_lens          | HLSL `glass_lens.hlsl`                 | 按 liquid_k               | 否         | 是            |
| DeepSea（深海）            | deep_sea            | egui 波纹叠加                              | 无                        | 是         | 否            |
| Aurora（极光）             | aurora              | egui 顶点网格                              | 无                        | 是         | 否            |
| Starfield（星空）          | starfield           | egui 粒子叠加（星点/星座连线/流星）             | 无                        | 是         | 否            |
| CrtTerminal（CRT 终端）    | crt_terminal        | egui 顶点网格 + 扫描线                        | CRT_TERMINAL             | 是         | 否            |
| FlutedGlass（长虹玻璃）      | fluted_glass        | **HLSL `fluted_glass.hlsl`** + egui 回退 | FLUTED_GLASS             | 否         | 是            |
| LavaLamp（熔岩灯）         | lava_lamp           | **HLSL `lava_lamp.hlsl`**（`sdf_union3` 暖色蜡团） | LAVA_LAMP                | 是         | 是            |
| NeonTube（霓虹灯管）        | neon_tube           | **HLSL `neon_tube.hlsl`**（黑底霓虹描边+泛光） | NEON_TUBE                | 是         | 是            |
| IceFrost（冰晶霜花·冬季限定）  | ice_frost           | **HLSL `ice_frost.hlsl`**（磨砂玻璃+冰晶裂纹+动态霜雾/闪点） | ICE_FROST                | 是         | 是            |
| LakeRipple（湖面水波·夏季限定） | lake_ripple         | **HLSL `lake_ripple.hlsl`**（湖水+波纹倒影） | LAKE_RIPPLE              | 是         | 是            |
| PluginMaterial         | plugin_material     | 插件材质                                   | 动态                       | 否         | 是            |

### 2.1 最初候选清单与落地状态

本会话最早我给过一份「还能做哪些皮肤」的候选清单（当时还在错误的 PR 仓库里看代码，误以为仓库只有基础几套；  
定位脚本修好后才发现星雨、深海、玻璃透镜早已存在）。下面按原始候选方向记录最终状态，接手时别重复造轮子：

| 原始候选                | 最初设想                                              | 当前状态                               | 实现位置 / 备注                                                                                                                                                  |
| ------------------- | ------------------------------------------------- | ---------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 极光（Aurora）          | 深夜蓝底 + 青绿/紫罗兰流动光带；我原判断「不需要 HLSL，按星雨/深海的 egui 方式加」 | 已实现（egui）                          | `themed_skins.rs::aurora_compose()`；后来用户反馈像散斑，重画为**连续弧带光帘**（下缘亮边 + 上方长光尾 + 竖向光柱 + 绿→青蓝→紫罗兰）。可调参数 `AURORA_FLOW` / `AURORA_MAX_LUMA`。                        |
| CRT 终端（CrtTerminal） | 复古绿色单色显示器：荧光屏 + 扫描线 + 回扫亮带                        | 已实现（egui）                          | `themed_skins.rs::crt_compose()` + `crt_scanlines()`；扫描线按岛体轮廓逐行裁剪、不越出圆角；调色板 `CRT_TERMINAL` 让整块界面泛荧光绿。                                                      |
| 长虹玻璃（FlutedGlass）   | 乳白半透玻璃 + 竖向圆柱棱纹；我最初标注「真折射需要 HLSL」                 | 已实现（先 egui 轻量版，后按用户要求升级 HLSL 真折射版） | 旧版 `themed_skins.rs::fluted_compose()` 仍在，作为拓扑变化 settling 期的回退；正式版 `shaders/fluted_glass.hlsl` + `fluted_glass_ps.bin`，按棱面法线折射 WGC 抓屏桌面。用户明确要求过「写 hlsl 的」。 |
| 星空（Starfield）       | 深蓝夜空 + 闪烁星点 + 星座连线 + 周期流星（2026-12-18 14:42 用户新提，不在最初候选里） | 已实现（egui） | `themed_skins.rs::starfield()`；亮星按空间最近邻连星座（每星最多 2 边、限 30% 面宽），流星 7~14s 一轮、3 颗/2 颗/1 颗随宽度；`SkinSpec` `NoRecolor/Flat/animates=true/Rgba(6,10,28,235)`，调色板无换色。 |
| 星雨（StarRain）        | 深紫夜空 + 缓缓闪烁的星点                                    | 仓库**原本已有**，本次未新增                   | `themed_skins.rs::star_rain()`；`animates()` 为 true。                                                                                                        |
| 深海（DeepSea）         | 深蓝渐变 + 缓慢流动的波纹                                    | 仓库**原本已有**，本次未新增                   | `themed_skins.rs::deep_sea()`；`animates()` 为 true。                                                                                                         |
| 玻璃透镜（GlassLens）     | 暗色棚灯光学、边缘折射聚成亮斑                                   | 仓库**原本已有**，本次未新增                   | HLSL `shaders/glass_lens.hlsl`（`glass_lens_ps.bin`），与长虹玻璃共享 lens 家族 cbuffer / 投影 / 底座语义；PS 不画控件透镜。                                                         |

## 3. 两套渲染路径与关键文件

### A. egui 绘制皮肤（星雨/深海/极光/CRT/长虹回退）

- `src/render/themed_skins.rs`：`star_rain()`、`deep_sea()`（painter 叠加）；`aurora_compose()`、`crt_compose()`、`crt_scanlines()`、`fluted_compose()`（纯函数顶点着色）。
- `src/core/app/app_paint.rs::paint_body`：各皮肤分支用 `shape::EdgeMap::of()` + `shape::sections()` + `shape::shade_mesh()`（细棱纹用 `shade_mesh_with_step`，见 `src/render/shape.rs`）；生成网格后若 `dock!=Top && !pill` 要把顶点 `map.apply()` 映射到屏幕（曾修过底部停靠漏映射的 bug）。
- 无抓屏、无 GPU pass；`animates()` 为 true 时 app_frame 以 30fps 环境刷新（见 `app_frame.rs` 的 `ambient`/`repaint_interval`）。

### B. HLSL GPU 玻璃（液态玻璃/玻璃透镜/长虹玻璃）

- 着色器：`shaders/glass.hlsl`、`shaders/glass_lens.hlsl`、`shaders/fluted_glass.hlsl`，预编译产物 `*_ps.bin`，共用 `shaders/glass_vs.bin`。
- cbuffer 布局固定（`GlassParams`，见 `src/d3d11/runtime.rs` 顶部）：`bounds, params, extra, tint, quad, misc, crect[32], cprm[32], cstyle[32], look, notch, lightcfg, meta, meta2`；`t0` = WGC 抓屏纹理，`s0` = sampler；输出**预乘 alpha**（blend = ONE / INV_SRC_ALPHA）。
- 常用参数：`bounds.xyzw` 岛体矩形（底原点设备像素）、`extra.x` 圆角、`extra.y/z` 画布宽高、`params.y` = ppp（含 island_scale）、`quad.y/z` 抓屏残差、`lightcfg.z` 投影开关、`lightcfg.w` 展开进度、`notch.z` 刘海、`meta2.w` 时间。
- 参数构建：`src/shell/winit_runner.rs::build_glass_params()`（UI 前）与 `src/d3d11/runtime.rs::refresh_glass_uniforms()`（UI 后）/ `refresh_control_uniforms()`。
- PS 选择：`runtime.rs::draw_glass()` 依据 `gpu_glass::lens_hlsl()` 与 `gpu_glass::fluted_hlsl()` 选 `glass.ps / lens_ps / fluted_ps`；`GlassPipeline` 里用 `include_bytes!` 内嵌 `.bin`。
- 标志由 `src/core/app/app_frame.rs::sync_visual_env()` 每帧同步；`src/shell/gpu_glass_stub.rs` 存放标志与控件快照（`set_body / set_shape / set_expansion / set_controls / set_lens_hlsl / set_fluted_hlsl`）。
- `paint_gpu_glass()`（`app_paint.rs`）只发布几何，实际绘制发生在 egui 之前的 D3D11 pass。
- `hlsl_glass_pass()`（`app/mod.rs`）仅 Liquid 为 true：只有 `glass.hlsl` 处理 `crect/cprm/cstyle` 控件透镜；玻璃透镜与长虹玻璃的 PS 不画控件，前景必须走 egui 矢量（`glassy()` 也仅 Liquid/PluginMaterial 为 true）。
- 拓扑变化（切显示器）后 `wgc::settling()` 的约 2s 内：液态/透镜用纯色兜底，长虹玻璃回退到 egui 顶点着色棱纹版。

## 4. 新增一套皮肤的标准清单

1. `src/core/model/appearance.rs`：加枚举、`ALL`（保持 PluginMaterial 最后）、`key/parse/label/description`、`animates()`、`is_gpu_glass()`，更新两个单测。
2. `locales/system.yml`：加 `model.<key>` 与 `model.<key>_description`（zh-CN / en）。
3. `src/render/skin_paint.rs`：若需换色（浅底深字等）加 `Palette` 常量。
4. `src/core/app/app_settings.rs::skin_palette()`：新皮肤 → `Some(新调色板)` 或 `None`。
5. `src/page/quota.rs::deepseek_badge_svg()`：加徽章 fill/rim。
6. `src/core/app/app_paint.rs::glass_fill()`：兜底底色（通知胶囊/预览/settling）。
7. 绘制二选一：
   - egui：`themed_skins.rs` 写纯函数 + `paint_body` 加分支（复制极光/CRT 分支结构，注意停靠顶点映射）；
   - HLSL：写 `shaders/<name>.hlsl`（复制 `glass_lens.hlsl` 的 cbuffer/SDF/阴影/sample_px 骨架）→ runtime 加 PS 与标志 → app_frame 同步标志 → `is_gpu_glass()` 纳入 → settling 回退处理。
8. 测试同步：
   - `set_theme.rs::skin_segmented_control_shows_all_skins_in_a_responsive_grid` 的 `labels` 数组（当前 12 项）；
   - `set_theme.rs::public_config_hides_discrete_gpu_preference_for_skins_that_need_no_capture`：需抓屏的皮肤加进第二个列表；
   - GPU 皮肤在 `ui_tests/misc.rs` 加 `lens_hlsl/fluted_hlsl/needs_glass_pass` 类断言。
9. 构建、测试、部署（见第 6 节）。

## 5. 坑与约定

- **换行符**：`appearance.rs`（CRLF + 首两行 LF）和 `set_theme.rs`（混合 CRLF/LF）不能用 python 文本模式整体 `write_text`，会把全文件换成 LF 导致 diff 爆炸；用 Edit 工具或字节级按 HEAD 风格回写。每次改完看 `git diff --stat` 是否只有几十行。
- **着色器编译**：fxc 在 `C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\fxc.exe`，用 PowerShell 调（Git Bash 会把 `/T` 当路径）：  
  `& "...\fxc.exe" /nologo /T ps_5_0 /E fs /Fo "E:\code\daozai-custom\shaders\xxx_ps.bin" "E:\code\daozai-custom\shaders\xxx.hlsl"`  
  改 HLSL 后必须重编 `.bin`，再 `cargo build`（`include_bytes!` 会把 bin 编进 exe）。
- **测试临时目录**：`DAOZAI_DATA_DIR=E:/code/daozai-custom/merge-work/test-data`（gitignore）。`skin_gallery` 是 ignored 测试，需 `DAOZAI_SKIN_PREVIEW_DIR`；`skin_gallery_resident` 在 Classic 首项就报 `partial update of unknown texture`，是既有夹具问题，与本改动无关。
- **工具**：`~/.workbuddy-ai/skills/daozai-custom-build/scripts/` 有 `locate_project.py`、`merge_shadow_check.py`、`pr_readiness_check.py` 等；`ui_probe.py` 需要 Pillow（当前 python 没装）。
- **部署**：停 `daozai` + `daozai-halo*` → 等 2 秒（否则 Program Files 文件被内存映射占用，Copy-Item 报「无法在使用用户映射区域打开的文件上执行」）→ 复制 `target/dev-release/daozai.exe` 到 `C:\Program Files (x86)\DaozaiCustom\daozai.exe`（按 AGENTS.md 不备份旧 exe）→ `Start-Process` → 查 `diagnostics/last-startup.log` 与 `settings.txt` 的 `skin=`。

## 6. 常用命令

```bash
# 在 E:/code/daozai-custom 下
RUSTC_WRAPPER= cargo check --locked --profile dev-release --lib --tests
RUSTC_WRAPPER= DAOZAI_DATA_DIR="E:/code/daozai-custom/merge-work/test-data" \
  cargo test --locked --profile dev-release --lib --features record -- --test-threads=1
RUSTC_WRAPPER= cargo build --locked --profile dev-release --bin daozai
sha256sum target/dev-release/daozai.exe
```

## 7. 当前未提交文件

```
 M docs/HANDOFF.md                （过程记录，含历次皮肤改动）
 M locales/system.yml
 M src/core/app/app_frame.rs
 M src/core/app/app_paint.rs
 M src/core/app/app_settings.rs
 M src/core/model/appearance.rs
 M src/d3d11/runtime.rs
 M src/page/quota.rs
 M src/render/shape.rs
 M src/render/skin_paint.rs
 M src/render/themed_skins.rs
 M src/settings/widgets.rs        （响应式分段控件，12 项网格）
 M src/shell/gpu_glass_stub.rs
 M src/ui/ui_tests/misc.rs
 M src/ui/ui_tests/settings/set_theme.rs
?? shaders/fluted_glass.hlsl      （**未跟踪，提交时务必一起加**）
?? shaders/fluted_glass_ps.bin    （**未跟踪，提交时务必一起加**）
```

## 8. 可继续的方向

- 长虹玻璃：`fluted_glass.hlsl` 里折射深度 `13.0 * ppp`、磨砂核 `2.6 * ppp`、透光率 `0.40 - 0.16 * smoothstep(...)` 都可调；egui 回退版参数在 `themed_skins.rs::fluted_compose`。
- 浅色皮肤的专注/休息按钮：配色统一由 `skin_spec::status_button_colors(accent, selected, light)` 给出（浅色表面=饱和红/绿底 + `Color32::BLACK` 字，深色表面=中性深底 + 白字），浅色判定走 `App::light_surface()`（`skin_spec::light_surface(settings.skin)` 或调色板 `light_paper`）。整块（底+预览+文字）必须由调用方用 `chrome_mark` / `keep_color_since` 包住，**文字要在 keep_color_since 之前画完**——否则换色后处理会把纯黑字映射成纸色（表现为白字，历史「改了几次还是白」的根因）。不要只看 `galley.job.sections[].format.color`，要断言 `galley.rows[..].visuals.mesh.vertices[].color`（渲染后的最终顶点色）。
- CRT：`crt_scanlines` 的 `step=3.0*scale, alpha=96`、回扫速度 `CRT_SWEEP=0.16`、调色板强调绿亮度可调。
- 极光：`AURORA_FLOW=0.55`、`AURORA_MAX_LUMA=0.125`，连续光帘形态见 `aurora_compose` 注释。
- 结构（**阶段 1 已落地，2026-12-18 12:15**）：新增 `src/render/skin_spec.rs`（`SkinSpec` 规格表，单一来源：调色板策略 / 控件材质 / shader 类型 / 兜底填充 / 徽章色 / 边缘高光），`Skin::spec()` 可查；`is_gpu_glass()/animates()/is_glass()`、`skin_palette()`、`glass_fill()/preview_fill()/glass_rim()`、`deepseek_badge_svg()`、`app_frame` 的 `lens_hlsl/fluted_hlsl` 与 `glassy()/hlsl_glass_pass()` 均改为读表；`lens_hlsl + fluted_hlsl` 两个 bool 已收为 `ShaderKind`。新增皮肤时先在 `Skin` 枚举 + `skin_spec::TABLE` 各补一项。
- 结构（**阶段 2 已落地，2026-12-18 12:38**）：新增 `src/paint/kit.rs` —— `ControlKit` 控件套件，由 `App::controls()` 每帧快照（`glassy` / `ctl_glass_ready` / 每个 `Ctl` 的 `ctl_scale` 与 `ctl_on_gpu`）。组件：`chip`（胶囊/玻璃按钮，含预览配方 `ChipStyle` + `PreviewSpec` + `ChipGuard` 换色保护）、`material_chip`（`material_capsule` 封装 + 选中底）、`soft_capsule`（矢量玻璃胶囊）、`disc`（圆形图标控件，命中响应仍由调用方创建）、`panel`（卡片底板）、`groove`（进度条底槽）、`selected`（tab 选中底）。已迁移：focus（含重置圆钮、专注/休息、喝水/起身按钮）、media（进度槽/圆钮/岛内歌词/音量浮层）、mail（去添加/筛选 chip/tab 选中底/两张卡片）、todo、shelf、clipboard、calendar_editor、calendar、quota、weather 的 GPU 缩放标志、extras 的 `setting_button_liquid`、全局齿轮与翻页箭头（`paint::chevron` 改为接收 `&Response + Ctl + &ControlKit`）。页面里不再出现 `if glassy / ctl_on_gpu / ctl_scale`（仅剩 clipboard 的 `droplet = glassy && hlsl_glass_pass()` 功能判定，属于融球水滴是否存在的条件，不是控件样式）。
- 结构（**阶段 3 已落地，2026-12-18 12:38**）：语义色角色 `skin_spec::{light_surface, status_button_colors}` + `App::light_surface()`，focus 页的 `light_skin` 分支与 `label_ink` 硬编码已删除，页面只调 `status_button_colors`；`keep_color_since` 只作为 `ChipGuard::KeepColor` 的内部实现存在。
- 已知小差异：`chip` 的矢量玻璃预览/缩放画布统一画在弹簧缩放的 `card` 上；改造前 mail 账号筛选 chip 的预览画在未缩放的 `c` 上（非液态玻璃的入场瞬间差 6% 缩放，肉眼基本不可见）。
- 几何单一来源（**阶段 4 已落地，2026-12-18 12:52**）：新增 `src/core/ctl_layout.rs` —— 控件几何表（`static_geom(ctl)` 静态控件、`media_disc/media_center`、`nav_disc/nav_center`、`seek_knob`、`mail_account`、`mail_tab`、`mail_tab_segment`、`cal_reminder`、`MEDIA_CTL_R/NAV_CTL_R/NAV_FLAT_R`）。`app_ctl.rs::ctl_geom_for` 只保留「控件本帧是否存在」判断并读表；focus/media/mail/todo/calendar_editor/calendar/quota/extras(± 按钮)/app_paint(齿轮)/nav/weather(日出入口与返回胶囊)/paint 的绘制坐标全部改为从 `ctl_layout` 取，页面不再硬编码控件几何。改控件位置/尺寸只改 `ctl_layout.rs` 一处。
- 未采用「绘制时登记几何」：`update_ctl_springs`（悬停/按压弹簧）在 UI 之前就要几何，且多条测试依赖 `ctl_geom()` 无帧可查；改为共享布局表后两处读同一份数据，语义不变。
- §7 未提交清单已过时：实际改动见 `git status`（含 `src/render/skin_spec.rs`、`src/paint/kit.rs`、`src/lib.rs`、`src/render/mod.rs`、focus/media/mail/todo/shelf/clipboard/calendar/quota/weather/extras/paint 等相关文件、`docs/SKIN_HANDOFF.md`）。
- 四款独立 HLSL 皮肤（**2026-12-18 13:16 落地**）：熔岩灯 `lava_lamp`、霓虹灯管 `neon_tube`、冰晶霜花 `ice_frost`（冬季限定）、湖面水波 `lake_ripple`（夏季限定）。新增 `shaders/skin_common.hlsl`（与 `glass.hlsl` 同款 cbuffer / 岛体 SDF 含刘海与左右停靠 / 4 层落影 / `sample_px` / `hash21`/`hash22`/`fbm3`），四个皮肤 shader `#include "skin_common.hlsl"` 只写 `fs`；编译产物 `*_ps.bin` 由 `runtime.rs` 用 `skin_hlsl()` 编码选择（0 默认/液态/材质，1 Lens，2 Fluted，3 Lava，4 Neon，5 Frost，6 Ripple；编码见 `skin_spec::ShaderKind::hlsl_code`，`app_frame::sync_visual_env` 每帧 `set_skin_hlsl`）。四款都在 `skin_spec::TABLE` 登记 `Fixed(调色板)` + `Flat` 控件 + `animates`（四款均 true；冰晶霜花 13:42 起也动态）；`glass_tick` 对 `animates` 的 GPU 皮肤静止空闲给 2 档（30fps）；`light_surface` 含 `IceFrost`。调色板见 `skin_paint.rs`（`LAVA_LAMP/NEON_TUBE/ICE_FROST/LAKE_RIPPLE`）。
- 皮肤选项变多时 `settings_segmented` 已做响应式等宽网格（窄窗口自动增加行数），但若皮肤数继续增长可再评估封顶 + 滚动方案。

- 冰晶霜花动态化 + 湖面水波点击涟漪（**2026-12-18 13:42 落地**）：
  - 冰晶霜花「很多小正方形」根因是旧闪点 `floor(local/(4*ppp))` 按 4 逻辑点整格判定 → 亮格是 4x4 实心方块；改为每 7.5 逻辑点晶格内随机中心的小圆点 + 随机相位闪烁，旧方块消失。同时加动态：fbm 霜雾缓慢漂移、裂纹冷光斜向游走、细霜花/闪点呼吸；`skin_spec::TABLE` 的 `IceFrost.animates` 改为 true（空闲 30fps，动效关闭时 `t=0` 自然静止）。
  - 湖面水波（13:55 再调）：取消所有圆形环境涟漪（之前会让没点的地方也出现涟漪/圆圈）；改为「风向涌浪 + 阵风」：7 组不同波长/方向/相速的 `dir_wave`（主涌浪沿风向略偏右上，短波在阵风区被吹起，另有横风交叉浪打破平行感），乘 `fbm3` 阵风包络 `gale/gain/chop`（阵风团块顺风扫过，局部波幅约 3 倍于平静区，像风吹水面 / 猫爪风）；全部解析梯度驱动倒影扭曲与高光。圆形波包 `ring_wave` 只保留给点击落水。
  - 点击落水：`app_frame` 在页面绘制后用 `ctx.input(primary_clicked) + interaction_snapshot(clicked==None) + panel.contains` 判定「点空白且未被控件消费」，写入 `gpu_glass::push_ripple_drop`（最多 4 滴，局部逻辑点相对中心、y 向上，`t0` 为落水时刻）；收起/切走皮肤/关闭动效时 `clear_ripple_drops`。`runtime::refresh_glass_uniforms` 仅在 `skin_hlsl()==6 && !material_glass_under()` 时把 4 个 vec4 槽位 `misc/meta/look/tint` 复用为 `[x, y, t0, amp]`（湖面 shader 不读这几路常规含义）；shader 内主波前 0.52 岛高/秒扩散、波包宽度随时间变宽、落水瞬间快速渐强后指数渐弱，并叠一个中心小水花。
  - 湖面水波加入两点（14:02，思路参考插件市场 `hxv1999.water-surface`「涟漪水面」但独立实现）：①倒影采样改为 RGB 三点色散 `sample_disp3`（沿波面梯度方向两侧偏移 ±1.8ppp·saturate(|g|·0.22)，R/B 单点与柔化中心按 0.78 混合，G 保留 3x3 柔化）；②波峰亮脊 `crest = smoothstep(0.10,0.38,h)*(1-smoothstep(0.38,0.78,h))`，加冷色水光 `(0.30,0.54,0.70)*crest*(0.30+0.26*gale)*(0.55+0.45*chop)`，阵风区和点击涟漪的浪尖更亮。
  - 点击与风浪的相互作用（14:13，替代 14:05 的“压制后恢复”方案）：按线性波叠加处理——点击只往原有风浪上加一个径向波包 + 落点凹坑（负向位移为主），**不再人为压制风浪**；同相处叠加加强（带着一起动），反相处自然抵消（浪脊被切断/打散），风浪本身照常继续传播；点击波包随时间扩散耗散（`dp.w * 1.05 * env`），残留的下降是波能自然耗散而非“恢复”。之前 `disturb/quiet` 圆盘压制方案已删除。
  - 湖面非线性破碎（白沫）+ 调试通道（14:33）：按视觉垂向尺度 `BREAK_VSCALE=0.083`（V≈1/12）把归一化坡度换算为有效表面坡度 `steep = |g|*V`；仅按**风浪场**（不含点击波包）判白沫：`foam = smoothstep(0.85*s, 1.15*s, steep) * crest * (0.60+0.40*gale) * chop`，`s = BREAK_SLOPE = 0.70`、`crest = smoothstep(0.12,0.38,h)*(1-smoothstep(0.50,0.85,h))`；颜色混入前用高频 `fbm3(local/(5*ppp)+...)` 打散成细碎喷沫（`foam_mask = saturate(foam*(0.55+0.75*foam_tex))`，与 `(0.88,0.96,1.0)` 按 0.72 混合）。阈值取值依据：与 HLSL 同式的 CPU 复现（`fbm3`/Voronoi 等一致，24 个时刻 × 160×64 网格，Aspect 2.5，SY=180 逻辑点）测有效坡度 mean 0.26 / p50 0.22 / p90 0.51 / p99 0.80 / max 1.24；最终白沫覆盖率：`s=0.65` 均值 1.42%/峰值 3.10%，`s=0.70` 均值 **1.01%**/强 0.33%/峰值 2.50%，`s=0.75` 均值 0.70%/峰值 1.94%，故选 0.70。调试通道：环境变量 `DAOZAI_LAKE_DEBUG=1|slope` 输出有效坡度灰度（0..0.8→0..1），`=2|mask` 输出白沫 mask（白=触发，可截图量覆盖率）；runtime `lake_debug_mode()` 读一次并只在 `skin_hlsl()==6` 时写入 `meta2.y`（不影响 glass_lens 的同槽含义）。
  - 冰晶霜花动态增强（13:55）：霜雾/冷色流漂移加快（`t*0.14/-0.09`、`cloud2` 反向流动并染蓝）、边缘霜带厚度呼吸 ±5.5 逻辑点、Voronoi 晶脉/细霜宽窄起伏 + 冷光带强弱从 16% 提到约 ±48%、每 ~9.5 秒一道柔光斜扫过冰面、主闪点加亮并新增随风平移的「飘雪冰尘」层。
  - 社区常见做法：水面用「高度场 + 解析梯度」或 2D 波动方程（heightfield simulation）/ Gerstner / FFT；单次点击涟漪常用解析阻尼波包 `A*exp(-d*t)*sin(k*r - w*t)` 或沿波前的高斯包络；多滴用 uniform ring buffer 存点击。冰晶类用 Voronoi/Worley 裂纹 + 格点随机亮点的闪烁（不要用整格 hash 阈值，否则就是方块）。
- 星空皮肤（**2026-12-18 15:01 落地**）：`Skin::Starfield` 插在 Aurora 之后，`Skin::ALL` 17→18，`skin_spec::TABLE` 18 行（`NoRecolor/Flat/false/NoShader/false/animates=true/Rgba(6,10,28,235)`，无换色、深底白字）；`locales/system.yml` 新增 `model.starfield` / `model.starfield_description`；`app_paint.rs` 的 StarRain/DeepSea 叠加分支扩到 Starfield 调 `themed_skins::starfield()`；`themed_skins.rs`（已修回 LF）新增 `starfield()`：星点 120 颗封顶（索引哈希、独立闪烁相位）、亮星按**空间最近邻**连星座（每颗最多 2 边、距离 12·scale~30% 面宽、最多 14 条）、流星 3/2/1 颗随宽度（周期 7~14s，活跃 1.1s，6 段渐隐尾迹+头部亮点），全部限制在收缩后的内侧矩形内；设置页皮肤网格测试更新为 17 项 5 行（4+4+4+4+1）。新增 3 个 `themed_skins::tests::starfield_*` 单测（确定性/星座+流星线/极小矩形跳过）。
