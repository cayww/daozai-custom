# 星空皮肤交接文档（2026-12-18 14:47）

> 用户先只要求做「星空」：**星点 + 流星 + 星座连线**。原计划的「按晨昏自动换色的时段皮肤」暂缓，
> 天气模块的日出日落数据可留到后续阶段（见文末）。
> 当前仓库：`E:\code\daozai-custom`；架构以 `docs/SKIN_HANDOFF.md` 为准（SkinSpec 表 + ControlKit 等已由另一位 agent 重构完成）。

## 1. 当前状态

**已完成（2026-12-18 15:01 验收）**：`themed_skins.rs` 已修回 LF；星座连线由索引相邻改为亮星空间最近邻（否则无连线）；
定向 + 全量测试通过（2054 passed / 0 failed / 155 ignored）；dev-release sha256 前 16 `df002df4df62cf88` 已部署（PID 8452）。以下为原始记录，留作追溯。

已修改文件（`git status`）：

```
 M locales/system.yml                  +6
 M src/core/app/app_paint.rs           +3/-1
 M src/core/model/appearance.rs        +12/-1
 M src/render/skin_spec.rs             +4/-1
 M src/render/themed_skins.rs          +新函数（但换行符被整体改成 CRLF，diff 虚高到 1213 行）
 M src/ui/ui_tests/settings/set_theme.rs +3/-1
```

## 2. 已完成的实现

### `src/core/model/appearance.rs`

- 枚举新增 `Skin::Starfield`，放在 `Aurora` 之后；
- `ALL: [Skin; 18]`（原 17），顺序与设置页网格一致；
- `key()` → `"starfield"`；`parse()` 接受 `"starfield" | "star_sky"`；
- `label()` → `crate::t!("model.starfield")`，`description()` → `crate::t!("model.starfield_description")`；
- `animates()` / `is_gpu_glass()` 等谓词现在由 `SkinSpec` 表推导（见下），此处无需再改。

### `locales/system.yml`

```yaml
model.starfield:
  zh-CN: "星空"
  en: "Starfield"
model.starfield_description:
  zh-CN: "深蓝夜空里的闪烁星点、星座连线与不定时掠过的流星"
  en: "A deep-blue night sky with twinkling stars, constellation lines and occasional meteors"
```

### `src/render/skin_spec.rs`（皮肤规格表 = 单一数据源）

`TABLE` 已改为 18 行，新增行紧跟 Aurora：

```rust
(Skin::Starfield, spec(NoRecolor, Flat, false, NoShader, false, true,
                       Rgba(6, 10, 28, 235), None, ("#d8d2ff", "#b9aeff"))),
```

含义：不换色（白字）、普通矢量控件、不画 GPU 控件透镜、无 HLSL/抓屏、非系统模糊、`animates=true`（30fps 环境刷新）、
兜底底色深蓝 `rgb(6,10,28) alpha 235`、DeepSeek 徽章淡紫。
`palettes_match_the_old_skin_palette_mapping` 测试的 `NoRecolor` 列表已加入 `Skin::Starfield`。

### `src/render/themed_skins.rs::starfield(painter, rect, t, scale)`（第 87 行附近）

纯 painter 叠加，无需 HLSL：

- **星点**：数量 `clamp(area/210, 14, 120)`，位置由索引哈希（黄金比例 0.61803398875 / 0.41421356237）决定，确定性、不随帧漂移；
  每颗星独立相位与周期（2.5~6.5s）慢闪；亮星判据 `fract(n*0.3183098861) > 0.72`，带柔光；
- **星座连线**：亮星按顺序两两相连，距离超过 `w*0.42` 跳过（避免横穿整块面板的乱线），淡蓝细线随 `t*0.35` 缓慢明灭；
- **流星**：宽岛 3 颗、中岛 2 颗、窄岛 1 颗；各自周期 `7 + m*3.5` 秒，每轮活跃约 1.1 秒；
  沿左上方向掠过，6 段渐隐尾迹 + 头部白点；
- 连线/尾迹限制在 `rect.shrink(min(3*scale,6))` 内，避免越过胶囊圆角/刘海。

### `src/core/app/app_paint.rs`

`StarRain / DeepSea` 的分支已扩展到 `Starfield`，按皮肤调用 `star_rain / starfield / deep_sea`；
仍复用同一段岛体底色填充（来自 `SkinSpec.fill = Rgba(6,10,28,235)`）。

### `src/ui/ui_tests/settings/set_theme.rs`

- `skin_segmented_control_shows_all_skins_in_a_responsive_grid` 的 `labels` 已加 `"星空"`（共 17 项，紧跟「极光」）；
- 行数断言改为 5 行（4+4+4+4+1）；第二行首项「悬浮云」左对齐断言不变。

## 3. 接手待办（按顺序）

1. **修换行符**：`src/render/themed_skins.rs` 原本是 LF-only，现被整体写成 CRLF（diff 虚高到 1213 行）。
   用 difflib 按 HEAD 风格回写（其他文件 HEAD/CUR 换行符一致，无需处理）：

   ```python
   import subprocess, pathlib, difflib
   LF, CRLF = b"\n", b"\r\n"
   f = "src/render/themed_skins.rs"
   h = subprocess.run(["git","show","HEAD:"+f], capture_output=True).stdout.split(LF)[:-1]
   c = pathlib.Path(f).read_bytes().split(LF)[:-1]
   sm = difflib.SequenceMatcher(None, h, c, autojunk=False)
   out=[]
   for tag,i1,i2,j1,j2 in sm.get_opcodes():
       if tag=="equal":
           out += [c[j]+LF for j in range(j1,j2)]
       elif tag in ("insert","replace"):
           out += [c[j]+LF for j in range(j1,j2)]
   pathlib.Path(f).write_bytes(b"".join(out))
   ```

   之后 `git diff --stat | tail` 里 themed_skins 应只剩约 +120 行。

2. **验证编译与定向测试**（当前尚未完成）：

   ```bash
   cd E:/code/daozai-custom
   RUSTC_WRAPPER= cargo check --locked --profile dev-release --lib --tests
   RUSTC_WRAPPER= DAOZAI_DATA_DIR="E:/code/daozai-custom/merge-work/test-data" \
     cargo test --locked --profile dev-release --lib -- --test-threads=1 \
     skin_spec themed_skins skin_segmented_control new_skins_have_distinct_rendering_paths
   ```

3. **补星空单测**（目前只有渲染函数，没有测试）：建议加在 `src/render/themed_skins.rs` 的 `mod tests`，
   用 `egui::Context::default().run_ui(...)` 拿 `painter` 与 `output.shapes`：
   - 同一 `t` 两次渲染的星点位置一致（确定性）；
   - `t=0` 与 `t=3` 的流星头部位置不同（流星随时间移动）；
   - 展开态宽度 419 时能找到 `Shape::LineSegment`（星座连线/尾迹）与足够多的 `Shape::Circle`；
   - 极小矩形（<8px）不产生图形。

4. **全量测试**：`cargo test --locked --profile dev-release --lib --features record -- --test-threads=1`
   （另一 agent 上次全量是 2048 passed；加星空与新测试后数字应上升）。

5. **构建并部署**：

   ```bash
   RUSTC_WRAPPER= cargo build --locked --profile dev-release --bin daozai
   sha256sum target/dev-release/daozai.exe
   ```

   PowerShell：停 `daozai` + `daozai-halo*` → 等 2 秒 → 复制 `target/dev-release/daozai.exe`
   到 `C:\Program Files (x86)\DaozaiCustom\daozai.exe` → `Start-Process` → 查 `diagnostics/last-startup.log`。
   按 AGENTS.md 不备份旧 exe。用户当前 `skin=fluted_glass`；若需实机看星空，可让用户自行在 设置 → 外观 → 皮肤 点「星空」，
   或停进程改 `settings.txt` 的 `skin=starfield` 再启动。

6. **文档收尾**：更新 `docs/HANDOFF.md`、`docs/SKIN_HANDOFF.md` 的皮肤清单表（新增 Starfield 行）与
   §2.1「最初候选清单」表（星空当时不在候选里，是用户 2026-12-18 14:42 新提的：「先只做星空吧，要流星/星座连线」）。

## 4. 坑与约定

- **SkinSpec 是单一数据源**：调色板、兜底底色、徽章色、`animates` / `is_gpu_glass` 都由 `TABLE` 推导；
  不要在 `app_settings.rs` / `quota.rs` / `appearance.rs` 再补 match 分支（这是另一位 agent 12:15-12:52 重构后的约定）。
- **控件换色**：语义按钮（专注/休息等）走 `ControlKit` + `ChipGuard::KeepColor`，浅色表面判定用 `skin_spec::light_surface()` / `App::light_surface()`，
  星空是深色表面，按钮保持深底白字。
- **换行符**：`themed_skins.rs` = LF-only；`appearance.rs` = CRLF（首两行 LF）；`set_theme.rs` = 混合 CRLF/LF；
  `skin_spec.rs` / `system.yml` = LF / CRLF 分别如上。不要整体 python 文本写；改完看 `git diff --stat`。
- **用户偏好**：不主动生成预览图（明确要求截图时才生成）；改完按惯例 dev-release 替换部署；汇报给 sha256 前 16 与 PID。
- **晨昏阶段（后续）**：`src/weather/mod.rs` 已有 `SunTimes`（`sunrise/sunset` timezone-aware）与 `solar_progress()`，
  来自 Open-Meteo daily 字段；无城市/缓存时回退固定钟点（例如 6:00/18:00）。做时段皮肤时可复用这套数据 + 本星空渲染函数，
  按太阳相位调天空底色与星星显隐；调色板切换要加滞回（参照 `liquid_k` 的深浅切换）。
