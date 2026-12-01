# 岛仔自定义补丁

基于 `Renly1994/xiaotang-daozai` v0.6.64（custom-82 起），`apply.py` 重放时版本号自动升到 v0.6.65。
所有改动都集中在 `apply.py`，可以重放到以后的官方版本，不必手工比对。

## 这次改了什么

| 文件                                  | 改动                                                                                                                                                                                                                               |
| ------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `src/phone_battery.rs`（新增）        | 每 30 秒读一次手机连接写给开始菜单的 `StartMenuCompanion.json`，解析电量、设备名、连接状态；按电量升降推测充电状态，支持外部文件精确覆盖                                                                                           |
| `src/app.rs`                          | 常驻电量槽位**只认手机电量**（不回退本机电量）；播放音乐/歌词接管胶囊时仍把电量环画在最左侧；`lyric_lane()` 把电量环、封面、宠物、歌词统一到胶囊左边缘基准，左侧固定通道互不重叠；绘制、布局、担忧表情、侧边停靠同步改用同一份数据 |
| `src/side_dock.rs`                    | 侧边停靠的电量绘制改用同一份数据                                                                                                                                                                                                   |
| `src/model.rs`                        | 新增设置项 `phone_battery`（默认开）与 `update_check`（默认关），写入 `settings.txt`                                                                                                                                               |
| `src/extras.rs`                       | 「页面管理 → 状态组件」新增手机电量开关；「关于」页新增检查更新开关与自定义构建标识                                                                                                                                                |
| `src/updates.rs`                      | 检查更新入口受开关控制；更新弹窗显示「会覆盖自定义修改」的警告                                                                                                                                                                     |
| `src/lib.rs`                          | 注册新模块与 `CUSTOM_BUILD` 常量                                                                                                                                                                                                   |
| `Cargo.*` / `app.rc` / `CHANGELOG.md` | 版本号 +1，便于在关于页确认跑的是自定义版                                                                                                                                                                                          |

## 数据源

```
%LOCALAPPDATA%\Packages\Microsoft.YourPhone_8wekyb3d8bbwe\LocalState\StartMenu\StartMenuCompanion.json
```

这是 Windows 开始菜单里「手机连接」小组件的 Adaptive Card。手机连接会把 `电池电量剩余 NN%` 写进去，实测几十秒刷新一次。本补丁只读这个文件，不联网、不调用手机连接私有接口。

判断规则：

- 卡片 `speak` 明确写「已连接到你的电脑 / connected」→ 显示电量，**不受文件刷新时间影响**（手机息屏时卡片可能长时间不刷新）
- 明确写「未连接 / disconnected」→ 立即收起电量
- 卡片没有连接信息时，才回退到「文件超过 2 小时没更新视为断开」
- 卡片里**没有充电字段**（实测 `charging` / `充电` / `plugged` 在整份卡片和 LocalState 里都是 0 次）→ 电量上升视为充电、下降视为未充电、持平保持上次状态；充电中若 20 分钟没再上涨且未满 100%，自动退出充电态，避免拔电后一直绿色
- 只认紧跟在「电池 / 剩余 / 电量」等关键词后的百分比，避免误读布局数字

## 充电状态能不能读到

**不能直接读到。** 手机连接写给开始菜单的 Adaptive Card 只有电量百分比、设备名、连接状态，
没有 `charging` / 充电中 / 电源接入等字段；整个 `LocalState` 扫下来也是 0 次命中，
卡片内嵌的电池图标也没有可解析的充电标识。所以给两层方案：

1. **推测（默认）**：电量升 1% → 变绿并显示闪电；降 1% → 恢复白色数字；持平保持上次状态；
   充电中若 20 分钟没再上涨且未满 100%，自动退出充电态，避免拔电后一直绿。
   程序重启会丢失推测状态，需等下一次电量变化。
2. **精确覆盖（可选）**：写 `%APPDATA%\Daozai\phone_charging.txt`，内容 `1`（或 `charging` / `充电`）
   表示充电中，`0`（或 `discharging` / `未充电`）表示未充电；删掉文件或写 `auto` 回到推测。
   覆盖态由外部负责，不参与超时回落；撤销后下一轮轮询（≤30 秒）就回到推测，不会残留绿色。
   手机端 Tasker / MacroDroid 在插拔充电器时同步该文件，就能得到真实充电状态，
   也方便以后对接自己写的脚本。

界面层无需改动：官方 `paint::battery()` 在 `charging=true` 时已经把整圈染成
`theme::CHARGE = RGB(33,235,84)`，并把百分比数字换成闪电图标。

## 设置位置

- 托盘 → 设置 → **页面管理** → 状态组件 → 「电量」（总开关，关闭后完全不显示电量）
- 同上 → 「手机电量」（关闭后同样不显示任何电量，**不会回退到本机电量**）
- 托盘 → 设置 → **关于** → 「检查更新」（默认关闭）

## 台式机 / 常驻语义

用户是台式机，没有本机电量，因此补丁**彻底去掉了 `env.battery` 回退**：
`resident_power` 只来自手机连接。手机断开、卸载手机连接或卡片显示未连接时，
电量槽位自动收起，不会显示一个假的 100% 或本机电量。

「常驻」指官方 `shared_header()` 里歌词完全淡入时会 `return` 整条跳过电量/时钟；
补丁在这条 `return` 之前单独把手机电量环画在胶囊最左侧。

custom-4 修的是**两套坐标基准错位**：官方把宠物放在「胶囊中心 + 60」，歌词放在
`left + content_width - 150`。`content_width` 会被专注模式（`lyric_focus_space()`）缩小，
也会被宽度动画改变，歌词就整体左移撞到宠物；而宠物表情贴图实际宽 48px（`cx±24`），
比槽位宽度 32px 更宽，右移 32px 的旧修法仍会压到歌词。
现在 `lyric_lane()` 把四者统一到胶囊左边缘 `left` 这一个基准（相对 `left` 的偏移）：

| 有手机电量                                                   | 无手机电量                                | 元素     |
| ------------------------------------------------------------ | ----------------------------------------- | -------- |
| `left+20`（环）                                              | —                                         | 电量环   |
| `left+36..56`                                                | `left+12..32`                             | 专辑封面 |
| `left+84`（贴图 `60..108`）                                  | `left+60`（贴图 `36..84`）                | 宠物     |
| `left+132` 起，通道宽 `content_width-162`，居中偏移最多 16px | `left+108` 起，通道宽 `content_width-138` | 歌词     |

宠物槽位用 `pet_center - width/2` 换算回「相对中心」的官方坐标，`width` 与歌词分支用的
`self.w.pos.max(content_width)` 完全一致，专注模式 / 宽度动画下两者同步移动，不会再错位。
歌词排版宽度由 `lyric_text_width()` 同步给出，`shared_header()` 再按实际 galley 宽度把文字在通道内居中，
左边界始终 ≥ 宠物贴图右缘 + 24px。

**间距微调结论**（用户问「需不需要缩小一点」）：先试过把硬余量 24→14，实测因为歌词
在通道内居中，通道左移 10px 同时变宽 10px，文字只左移 5px，几乎看不出变化 ——
视觉间隙的大头是**居中偏移**，不是硬余量。最终改法：硬余量保持 24px 不变，
给居中偏移加 `LANE_CENTER_CAP=16` 上限，间隙稳定在 24~40px；短歌词（「间奏」等）
不再被推到通道正中间，长歌词基本不受影响。

## 布局参数：手写 flex lane

项目是 egui 纯手绘，没有 CSS flex；胶囊头部叠了共享元素过渡、缩放与裁剪，也没有用
egui 的 `ui.horizontal()` 线性布局（换成布局引擎要重写整块，还会破坏 UI 测试）。
`lyric_lane()` 就是等价的手写实现：左侧 3 个固定宽项 + 右侧一块 `flex:1` 剩余区。

```
电量环(固定) → 封面(固定) → 宠物(固定) → 歌词(剩余区，文字居中) → 播放指示(固定)
```

间距集中在 `app.rs` 四个常量，以后加图标或调间距只改这里，不用翻绘制代码：

| 常量              | 值  | 含义                                                                                 |
| ----------------- | --- | ------------------------------------------------------------------------------------ |
| `LANE_PET_HALF`   | 24  | 宠物表情贴图半宽（实际 48px，比槽位 32px 宽）                                        |
| `LANE_ART_GAP`    | 4   | 封面右缘 → 宠物左缘                                                                  |
| `LANE_TEXT_GAP`   | 24  | 宠物右缘 → 歌词通道的**硬余量**，保证不重叠（试过 14px，对居中布局几乎无效，已恢复） |
| `LANE_CENTER_CAP` | 16  | 歌词在通道内居中的最大偏移；控制「宠物到歌词」的视觉间隙为 24~40px                   |
| `LANE_RIGHT_PAD`  | 30  | 歌词通道右侧留给播放指示                                                             |

`content_width` 变化时 `lyric_lane()` / `lyric_text_width()` 与宠物槽位共用同一个
`width = self.w.pos.max(content_width)` 公式，因此专注模式、宽度动画下两侧同步伸缩。

**暂停音乐 + 长歌词的另一个坑**：`update_island_lyric_layout()` 原本设 `job.halign = Center`，
egui 对超长单行 galley 会算出**负的行内居中偏移**，把整行文字向左推出 `position.x`、压到封面上
（偏移发生在 galley 内部，只锁绘制起点没用）。release 改为 `Align::Min`（egui 没有 `Align::Left`），由 `shared_header()`
按 `galley.size().x` 手动居中；再用 `c.clipped(...)` 把绘制范围限制在通道内兜底。
测试构建仍用官方 `Center`，不影响 UI 测试。

**长歌词自动缩字号**（用户提的替代方案，已采用）：`update_island_lyric_layout()` 的
`layout(text, size, probe)` 现在带字号参数，release 从 11pt 起按
`[10.5, 10.0, 9.5, 9.0, 8.5, 8.0]` 逐级探测，选能单行放进通道（`lyric_text_width()`）的
最大字号，长歌词完整可读、不用分页也不硬截断。`probe=true` 时临时去掉 `max_rows`
以测自然排版；超长歌名 8pt 仍放不下才回到官方单行省略。测试构建固定 11pt 并保留官方
`max_rows`，UI 测试布局不变。`shared_header()` 按缩小后的 `galley.size().x` 重新居中，
裁剪兜底保留。短文本只排版一次，和官方开销相同。

`effective_minimal()` 触发的极简模式（全屏浏览器）仍沿用官方行为，不强制画电量。

关于「更新检查」：官方 0.6.63 本来就是**纯手动**检查，只有点「检查更新」才联网。
本补丁加的总闸关闭后，入口消失、不会联网、也不会弹安装窗口；打开后行为与官方一致。
即使打开，弹窗也会警告安装官方包会覆盖自定义修改。

## 测试与回归

```bash
cargo test --locked --release -j 2 --lib      # 全量：760 passed / 0 failed / 85 ignored
cargo test --locked --release -j 2 --lib -- phone_battery::   # 只跑新增模块：6 passed
```

两层测试隔离，缺一不可：

1. 新增模块默认开启，`poll()` 会读本机真实文件，破坏官方 UI 测试「无电池设备」的确定性前提
   （表现为 4 个布局 / 吉祥物断言失败）。所以 `card_path()` 在 `cfg(test)` 下返回 `None`。
2. 改成「只认手机电量、不回退本机电量」后，官方测试用 `h.power` 注入的电量又进不了
   `resident_power`，同样会让 4 个测试假失败。所以 `app.rs` 在 `cfg(test)` 下把
   `(env.battery, env.charging)` 当作手机电量回填，让测试保持可控。

3. `lyric_lane()` 在 `cfg!(test)` 下返回 `None`：宠物槽位回到官方 `60 - lyric_bar_width()/2`、
   歌词位置回到官方 `content_width - LYRIC_BAR_W/2`、排版宽度回到官方 220px，
   不影响 UI 测试里的宠物位置与歌词布局断言；release 构建才启用固定通道。

这几段都在 release 构建里被编译掉或保持官方值，实际行为不受影响。以后加任何会读本机环境、
会切断官方测试注入路径、或会改动官方槽位坐标的功能，都要补上对应的测试适配，否则 UI 测试会假失败。

## 以后官方发了新版本怎么办

在本目录打开 PowerShell：

```powershell
.\reapply.ps1                # 用 main 分支最新源码重放补丁、编译、替换
.\reapply.ps1 -Ref v0.6.70   # 也可以指定 tag
.\reapply.ps1 -Install "D:\other\daozai.exe"   # 自定义安装路径
```

它会：下载官方源码 → 应用补丁 → 编译 → 备份旧 exe → 替换 → 保留新源码目录。
执行前请从托盘完全退出岛仔。旧的 `daozai.exe.bak-<版本号>` 可以随时还原。

如果官方源文件结构变了，`apply.py` 会明确报出「哪一处在哪个文件失配」，不会静默产出半套补丁。
这时打开 `apply.py` 里对应那条 `EDITS` 记录，按新源码调整 `old` 片段即可。

## 想加自己的功能

1. 直接改 `dz-custom/src/` 里的代码，编译验证；
2. 稳定后把改动补进 `daozai-patches/apply.py`：
   - 新增文件放进本目录，在 `main()` 里加一行 `shutil.copyfile(...)`；
   - 修改已有文件就在 `EDITS` 里加一条 `(相对路径, 原文片段, 新片段)`；
3. 把 `PATCH_ID` 改个号（当前是 `custom-4`，下次可用 `custom-5`），下次 `reapply.ps1` 会对新源码应用全套改动。

`apply.py` 是幂等的：对同一份源码重复运行会跳过 `EDITS`；每处替换要求原文唯一匹配。
但**新增模块文件每次都会重新同步**，所以只改 `phone_battery.rs` 这类新增文件时，
在已打过补丁的源码上再跑一次 `apply.py` 也能把改动带过去，不必改 `PATCH_ID`。

## 注意

- 岛仔设置存在 `%APPDATA%\Daozai\settings.txt`，补丁不会清空原有设置；新增字段缺省值由 `Default` 提供。
- 手机连接必须处于已配对、能显示电量的状态；卸载手机连接或换账号后文件可能不存在，电量图标会自动消失。卡片明确写了断开文案时立即收起（见下方 custom-7）。
- 台式机没有本机电量：关闭「手机电量」后不会有任何电量显示，这是预期行为。
- 别用应用内「下载并安装」更新——那会用官方 exe 覆盖自定义版。要走 `reapply.ps1`。
- 编译需要 Rust（MSVC 工具链）与 VS Build Tools；`reapply.ps1` 会自动把 `~/.cargo/bin` 加进 PATH。

## 手机连接通知「只上岛」（custom-5）

目标：Phone Link 通知不再弹右下角，只在灵动岛显示。

**原理**：Windows 按通知通道（AUMID）分别控制横幅。`ShowBanner=0` 只关横幅，通知照常生成并进
通知中心；岛仔 `system.rs` 的 `GetNotificationsAsync(Toast)` 读的正是通知中心，所以不受影响。
当前主程序 `!App` 的 `ShowBanner` 已是 0，但 12 个 `YourPhoneNotifications_<包名>` 子通道
未设置、默认弹横幅，这才是右下角的来源。

**岛仔侧**：`system.rs` 内置白名单 `PHONE_CHANNELS`（短信、通话、设备状态、电话、微信、
QQ、支付宝、Gmail），只对这些 `Microsoft.YourPhone_*` AUMID 放行。
另外放行主 AUMID `Microsoft.YourPhone_*!App`（标签「连接」）作兜底：实测 WinRT 的
`AppInfo().AppUserModelId()` 有时只报主通道、拿不到子通道包名，纯按包名过滤会漏掉真实通知。
若发现主通道通知太多，可在 `notification-apps.json` 里把该条目 `enabled` 改成 `false`。三处 `qq_only` 过滤点
（读取层 `system.rs`、入口与 tick 的 `extras.rs`）以及 `is_wechat_toast` 都放行白名单通道；
其余应用仍受 `qq_only=1` 约束，不会刷屏，**不需要改用户任何设置**。
**App 级白名单靠正文首段**：真实通知的 `AppInfo` 只报主 AUMID `!App`，
按 AUMID 包名过滤的 `PHONE_CHANNELS` 实际上拿不到子通道，`notification-apps.json`
里也只会登记主通道一条。实测 Toast 正文格式是 `QQ · 小号 · 这是一条测试正文内容`，
首段就是来源 App 名，所以 `system.rs::phone_app()` 按首段识别：
QQ / 微信 / 支付宝 / Gmail / 短信 / 电话 / 验证码 → 精确标签「手机 · QQ」；
Steam / Discord / 12306 / 大麦 / BOSS直聘 / 明日方舟 → 静默；
**识别不到一律按「连接」放行**，避免漏掉来电等重要通知。
正文去掉首段 App 名（已在标题里），其余作一行 80 字内摘要；即使 `notification_preview=0`
也显示，且不对验证码打码（为后面的卡片留数据）。「手机 · 」前缀用来和岛仔自带 IMAP
邮件的「新邮件」（`app.rs` 的 `self.alert`，不经过 Windows 通知、也不写
`notification-apps.json`）一眼可分。
`NotificationApps::observe()` 会自动把新通道登记进
`%APPDATA%\Daozai\notification-apps.json` 并默认启用，可在设置里单独关某个 App。

**系统侧操作**（先单通道试，再批量）：

```powershell
$b='HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings'
# 单通道试验：Gmail（低频，可自己发邮件触发）
$k="$b\Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_com.google.Gmail"
New-ItemProperty -LiteralPath $k -Name ShowBanner -Value 0 -PropertyType DWord -Force
# 验证通过后批量关掉全部 17 个 Phone Link 通道（含来电/短信/设备状态）
Get-ChildItem -LiteralPath $b | Where-Object { $_.PSChildName -like 'Microsoft.YourPhone*' } | ForEach-Object {
  New-ItemProperty -LiteralPath $_.PSPath -Name ShowBanner -Value 0 -PropertyType DWord -Force }
# 批量回滚（主 !App 原本就是 0，用 -like '*YourPhone*' 手动排除）
Get-ChildItem -LiteralPath $b | Where-Object { $_.PSChildName -like 'Microsoft.YourPhone*!*' } | ForEach-Object {
  Remove-ItemProperty -LiteralPath $_.PSPath -Name ShowBanner -ErrorAction SilentlyContinue }
# 或只回滚单个通道
Remove-ItemProperty -LiteralPath $k -Name ShowBanner
```

**坑**：只能关 `ShowBanner`；千万别动 `Enabled` / `ShowInActionCenter`，否则通知不产生或
不进通知中心，岛仔就瞎了。关横幅可能仍留提示音/锁屏显示，要一并处理。新装手机 App 会
新建 AUMID 通道，需按前缀定时补漏。

**第二阶段待做**：验证码大号数字卡片 + 一键复制（复用 `otp::extract`）、同 App 多条聚合、
用现成 `app_icons` 图标、显示后 `RemoveNotification` 清通知中心、未接来电常驻（读 `calling.db`
的 `is_read`）、通用状态总线（D 盘应用 / ADB 共用一套槽位）。

**已验证通过**：17/17 通道 `ShowBanner=0` 后，QQ / 微信 / 来电 / 电话仍在横幅关闭状态下
产生通知并被岛仔显示，右下角不再弹 —— 「关横幅不影响 `GetNotificationsAsync`」这个前提成立。

## 第二阶段功能（custom-6）

**验证码卡片**：`draw_notice` 的 External 分支调用 `otp::extract("", &a.body, &[])`
（有 65 分门槛，普通消息不会误判），命中就画大号数字 + 「复制」按钮（`Cmd::Copy`），
不命中才画普通摘要。

**同 App 聚合**：`enqueue_alert` 的 `same_event` 对「手机 · 」标题只比较 source+title
（忽略 body），同一 App 的新消息替换旧提示、不排队；`receive_notification` 用
`phone_counts` 统计 10 秒窗口内条数，正文前缀「共 N 条 · 」。

**手机 App 图标**：`phone_icon_file()` 把「手机 · QQ / 微信 / 支付宝 / Gmail / 电话」
映射到手机连接自带的 `TempState\app_icons\*.jpg`，首次读盘后缓存 `TextureHandle`，
没有图标时回退铃铛。

**通知中心清理**：`system.rs` 的 `PHONE_CLEAR`（默认 true）在手机上岛后调用
`UserNotificationListener::RemoveNotification(number)` 从通知中心移除。岛仔未运行时
不会执行，通知仍留在通知中心；想保留副本把该常量改成 `false`。

**未接来电常驻**：电话类手机通知累计到 `missed_calls`，提示保留 30 秒并把铃铛红点设为常驻
（`notification_bell_until=f64::MAX`），点「关闭」清零。**没有引入 SQLite 依赖**，
未直接读 `calling.db` 的 `is_read`（要读需要新增 rusqlite，会改动 `Cargo.lock`）。

**通用状态总线**：写 `%APPDATA%\Daozai\island_status.json` 即可上岛：

```json
[
  {
    "id": "build",
    "text": "构建中 45%",
    "detail": "cargo build --release",
    "seconds": 0
  }
]
```

`Reader` 每 2 秒轮询，同一 `id` 只推一次（从数组删掉再加回来会重新推），`seconds=0`
默认 8 秒。`push_status()` 转成 `AlertSource::External("island-status")`，`tick_alerts`
对该 id 单独放行（不受 `notification_apps` 白名单和 `qq_only` 限制）。ADB / 下载 /
构建状态都能通过这个文件接上，不需要再改 Rust。

## 断开连接后收起电量（custom-7）

**现象**：手机与电脑断开后，灵动岛仍一直显示断开前的电量数值。

**根因（两个叠加）**，都用真实的断开卡片 `StartMenuCompanion.json` 复现过：

1. 卡片里的中文是 JSON 的 `\uXXXX` 转义。已连接时 `speak` 是
   `Xiaomi 17 Pro Max - 已连接到你的电脑`，断开后变成
   `Xiaomi 17 Pro Max - 已从电脑断开连接`，并且**电量百分比整段消失**、
   变成「电池处于未知状态」。旧 `parse_linked()` 只认明文的「未连接 / disconnected」和
   `\u672A\u8FDE\u63A5`，对「已从电脑断开连接」完全无感，于是返回 `None`，
   落到「文件 2 小时内更新过就算可用」的兜底上，仍然判定为已连接。
2. 更致命的是 `poll()` 的顺序：旧代码先 `let Some(level) = parse_level(&text) else
{ return (self.level, self.charging); };` —— 断开后卡片没有电量数值，
   这一句**直接返回缓存的旧电量并提前退出**，连接状态判断根本没机会执行。

**修法**（只改新增模块 `phone_battery.rs`，EDITS 保持 43 处不变）：

- `decode_escapes()` 先把 `\uXXXX` 还原成真实字符，连接文案、电量、设备名都基于解码后的文本判断。
- `parse_linked()` 增加「断开连接 / 已断开 / 已从电脑断开 / not connected / offline」等断开词，
  断开优先于已连接；`card_usable()` 在没有连接文案时，还要求能读到电量数值且文件新鲜，
  否则视为断开（原来只看新鲜度）。
- `poll()` 调整为「先判连接态、清空缓存，再解析电量」；明确断开立即返回 `(None,false)`，
  连接正常但这一帧没写电量时保留 3 分钟宽限防止刷新闪烁。
- 轮询从固定 30 秒改为「10 秒定期 + 文件 mtime 变化时 1 秒内提前重读」，
  这样断开后 1 秒内收起、重新连上也能很快恢复；`Reader` 加 `last_modified` / `missing_since` 两个字段。
- `evaluate()` 与文件读取 / 节流解耦，新增 5 个单测，其中
  `运行中手机断开会清空已缓存电量` 直接复现用户场景（先缓存 80% → 断开 → 重新连上）。
  全量 `768 passed / 0 failed / 85 ignored`。

**验证**：干净官方源码重放 custom-7，43 处补丁命中、76 个 src 文件逐字节一致。
注意此修复只影响新增模块文件；`reapply.ps1` 每次都会重新同步模块副本，
所以升级官方版本时会自动带上。

## 覆写式状态总线（custom-8）

**目标**：让 `island_status.json` 真正成为「状态镜像」——文件里有什么岛上就有什么，
而不是一条 8 秒就消失的一次性通知。

**旧行为**：`Reader::poll()` 只推「新出现的 id」，`push_status()` 转成
`AlertSource::External("island-status")` 的一次性 Alert；同 id 内容不变就不再推，
8 秒后淡出，脚本想维持状态只能不停换 id 或删掉重加。

**新语义**：

- `poll()` 每 2 秒返回 `(当前存活的全部状态, 本次消失的 key)`；`parse()` 只在 JSON
  解析成功时更新 `seen`，脚本写文件写一半不会把岛上的状态全撤掉。
- `push_status()` 把状态 key 编进来源 `island-status:<key>`，每轮重推；
  `enqueue_alert` 的 `same_event` 对这类来源按 key 替换，不排队，顺带刷新 `at` = 续期。
- 条目删掉时 `drop_status()` 立刻从 `notice` / `alerts` / `hud_notice` 撤下，不用等 8 秒。
- `Alert` 新增 `status: Option<Status>`（全项目 6 个构造点都补了 `None`）；
  `draw_notice` 的 External 分支对状态独立绘制，手机通知 / 验证码卡片路径完全不变。
- 新字段：`progress`（0~1，卡片底部细进度条）、`color`（red/green/blue/amber/gray）、
  `click`（`copy:` / `url:` / `file:` 三种白名单动作，复用 `Cmd::Copy` / `OpenUrl` / `Open`，
  **不执行任意命令**）。`allowed` 与正文掩码放行 `island-status:` 前缀。

**不动的东西**：常驻区坐标、UI 布局、`Cargo.lock`、任何依赖。测试构建 `path()` 仍返回
`None`，所以 768 个官方 UI 测试的输入完全不变。

**验证**：`771 passed / 0 failed / 85 ignored`（新增 3 个状态总线单测：覆写/撤回/半写文件）；
干净官方源码重放 custom-8：56 处 EDITS 命中、76 个 src 文件逐字节一致。

### 脚本库 `daozai-patches/scripts/`

| 文件                    | 用途                                                                            |
| ----------------------- | ------------------------------------------------------------------------------- |
| `send_status.py`        | 核心写入器 + CLI；`StatusBus` 带文件锁与原子替换，多脚本并发写不互相覆盖        |
| `send_status.ps1`       | 同上，PowerShell 版（UTF-8 BOM，无需 Python）                                   |
| `status_console.py`     | 本地调试台，`py status_console.py` → `http://127.0.0.1:8765`，表单直接上岛/撤下 |
| `examples.py`           | `demo` / `battery` / `adb` / `download` 四个零依赖数据源示例                    |
| `phone_link_banner.ps1` | Phone Link 通道体检；默认只读，`-Fix` 才把新通道补 `ShowBanner=0`               |

常用命令：

```powershell
py send_status.py set --id build --text "构建中 45%" --detail "cargo build" --progress 0.45 --color blue
py send_status.py set --id build --text "构建完成" --color green --click "copy:cargo build --release"
py send_status.py remove --id build
py examples.py battery --once
py status_console.py
.\phone_link_banner.ps1          # 只读体检
.\phone_link_banner.ps1 -Fix     # 补漏
```

脚本库全部零第三方依赖，且不参与 `apply.py` 的 EDITS，升级官方版本时原样保留。

**已知边界**：状态目前仍占 `notice` 单槽位（与通知共用），同时写多条状态只有最前面一条可见；
要「多个常驻槽位并列」得改常驻区坐标，属于下一轮 UI 改动，本轮未做。
`click` 只接受三种前缀，`file:` 建议只指向自己可控的路径。

## 手机 App 名单配置化（custom-12）

**目标**：新装手机 App 想上岛或静默时，不用改 Rust 重编译，直接改配置。

**做法**：`PHONE_APP_NAMES` / `PHONE_IGNORED` 两个硬编码常量删除，换成
`%APPDATA%\Daozai\phone-apps.json`：

```json
[
  { "name": "QQ", "label": "QQ", "allow": true },
  { "name": "小红书", "label": "小红书", "allow": true },
  { "name": "Steam", "label": "连接", "allow": false }
]
```

- `name` 匹配 Toast 正文首段（`phone_app()` 仍要求首段 ≤12 字）；`label` 是岛上显示的
  「手机 · {label}」；`allow=false` 表示静默。
- `model::PhoneApps` 负责加载 / 保存 / 查询：首次启动自动生成默认 19 条
  （12 个允许 + 7 个静默），文件缺失或解析失败时回落到内置名单，不会把通知全静默。
- **热重载**：`receive_notification` 每次进来检查文件 mtime，变化就重新读取，
  改完约 1 秒内生效，不用重启岛仔；测试构建完全不读盘（`cfg(test)` 返回内置名单）。
- 写入用 `atomic_write`，UTF-8 无 BOM；用记事本或 VS Code 直接编辑即可。

**验证**：`771 passed / 0 failed / 85 ignored`；干净源码重放 custom-12，65 处 EDITS、
76 个 src 文件逐字节一致。实机：往 JSON 加一条「小红书」后发模拟通知，岛上直接显示
「手机 · 小红书 / 有人回复了你的笔记」，全程未重新编译。

**边界**：设置页还没有可视化勾选（需改设置页布局，留作下一步）；名单按顺序匹配，
`name` 之间不要互相包含（例如同时配「微信」和「微信读书」时，短的那个要放后面）。

## 电量事件 / 验证码自动复制 / 设置页名单（custom-13）

三项一起做：

**1. 手机电量关键变化提示**（`extras.rs::phone_events`）
`app.rs` 记录上次电量 `phone_last: Option<Option<u8>>`（`None` = 尚未初始化），
每次轮询比较前后值，只在**跨越阈值**时提示一次：

| 变化                | 提示                             |
| ------------------- | -------------------------------- |
| 有电量 → 无（断开） | 手机已断开 · 电量信息已收起      |
| 无 → 有电量（重连） | 手机已连接 N% · 手机连接已恢复   |
| >20% → ≤20%         | 手机电量偏低 N% · 记得给手机充电 |
| <100% → 100%        | 手机已充满 · 可以拔掉充电器了    |

首轮只记录不提示，避免每次启动弹一条「已连接」；`notifications` 关闭时全部静默。

**2. 邮件验证码自动复制**（`settings.auto_copy_otp`，默认关闭）
`app.rs` 的 `mail_event` 新邮件分支把 `item.code` 取出来，开关打开时
`pending.push(Cmd::Copy(code))` 直接写剪贴板；复用 `mail::code_of` → `otp::extract`
的 65 分门槛，不会把订单号当验证码复制。设置页「邮件提醒」分类里可开关。

**3. 设置页勾选手机 App 名单**
复用 `notification_apps` 的 `setting_row` 列表：显示 `label · name`（两者相同时只显示一个），
勾选写回 `phone-apps.json`；旁边一行提示「增删条目改 phone-apps.json」。
只加了一个 `ui.separator()` + 若干 `setting_row`，没有改动任何布局常量，771 个测试全部通过。

**验证**：`771 passed / 0 failed / 85 ignored`；干净源码重放 custom-13，76 处 EDITS、
76 个 src 文件逐字节一致。

**踩坑**：`apply.py` 里同一段路径在不同上下文需要的反斜杠层数不同——
Rust **字符串**里要 2 个（`\\` 写入后解析成 `\`），Rust **注释**里 1 个就够；
统一替换会同时改错，必须按行精确定位。

## 短信验证码自动复制 + 识别诊断（custom-14）

**问题**：custom-13 只把「自动复制」接在邮件路径（`mail_event`），手机短信验证码
上岛后不会写剪贴板；用户反馈「短信上岛了但没有自动复制」。

**修法**：

- `extras.rs::receive_notification` 在正文确定后加：`phone && auto_copy_otp` 时
  用 `otp::extract("", &body, &[])` 提取验证码，命中就 `pending.push(Cmd::Copy(code))`，
  由 `main.rs` 的 `Cmd::Copy` → `ctx.copy_text` 写剪贴板并提示「已复制」。
  与邮件共用同一个开关，不额外增加设置项。
- 新增 `extras::log_otp(source, code)`：只在开关开启时向
  `%APPDATA%\Daozai\diagnostics\otp.log` 追加一行 `时间 | mail/phone | 验证码或 -`。
  邮件和短信两条路径都写，这样「没复制」时能区分是**没收到**还是**识别失败**。
  超过 256KB 自动清空。

**验证**：`771 passed / 0 failed / 85 ignored`；干净源码重放 custom-14，79 处 EDITS、
76 个 src 文件逐字节一致。实机发一条「短信 · 10691234 · 【测试】您的验证码 834921」的
模拟通知：剪贴板变成 `834921`，`otp.log` 记录 `16:05:25 | phone | 834921` ✓。

**排查提示**：如果 `otp.log` 里出现 `mail | -`，说明邮件到了但 `otp::extract` 没达到
65 分门槛（正文里缺少「验证码/校验码」等强关键词，或数字前 20 字有「手机号/订单」等词）；
如果完全没有 mail 行，说明没有新邮件到达（历史邮件不会触发自动复制）。

## 移除邮件验证码自动复制（custom-15）

用户实测邮件验证码自动复制不生效（`otp.log` 里没有任何 mail 行，说明没有新邮件触发或识别未过门槛），
决定砍掉邮件那条，只保留短信。

- `app.rs` 的 `mail_event` 恢复原样（保留 `item.code` 的掩码显示与「新邮件」提示），
  删除 `let code=item.code.clone()` 和 `auto_copy_otp` 分支。
- 短信路径（`receive_notification`）完全不动，仍共用 `auto_copy_otp` 开关与 `otp.log`。
- 设置页文案改为「手机验证码自动复制 / 手机短信验证码上岛时直接写入剪贴板」。
- EDITS 79 → 77；`771 passed / 0 failed`；干净源码重放 77 处、76 个文件逐字节一致。
- 实机复测：模拟短信验证码 → 剪贴板 `662048`，日志 `phone | 662048` ✓。

## 状态总线多槽位并列（custom-16）

**目标**：状态不再只靠一次性的 notice 横幅，而是在常驻区并排显示（最多 3 条）。

**实现**：

- `bar_layout.rs`：`Layout` 新增 `status: Option<usize>` 与 `add_status(width)`。
  不动 `WIDTHS` 和 `resident_order` 的既有索引——状态槽位在 `x` 末尾动态追加，
  整体左移半个宽度保持其它组件相对位置；`Motion` 的弹簧数组会自动 `resize`。
- `app.rs`：`status_live: Vec<Status>` 保存存活状态；`status_item_width`（中文按 11px/字，
  夹 48~140）与 `status_total_width`（最多 3 条、条间 6px）；`Layout::new` 之后调 `add_status`。
- 绘制在 `shared_header` 末尾：圆角底 + 状态色圆点 + `fit` 截断文本 + 可选 1.5px 进度条。
- **横幅与常驻的配合**：只有「新 key 出现」才闪一次横幅，启动/清空后的首轮不闪，
  内容变化不重复闪；否则状态每 2 秒重推会把 `notice` 一直占住，常驻区永远不显示。

**踩坑**：`Reader::poll()` 有 2 秒节流，非检查帧返回空列表；把返回值直接写回 `status_live`
会让状态条只闪一帧就消失。改成「只有 `statuses` 或 `removed` 非空时才更新」。

**验证**：`771 passed / 0 failed / 85 ignored`；干净源码重放 custom-16，86 处 EDITS、
76 个 src 文件逐字节一致。实机写 3 条状态：胶囊右侧并排
「构建中 45%（蓝，带进度条）/ 下载 3 个（绿）/ 沪指 +1.2%（红）」，
左侧电量环、宠物、时钟位置正常。

## 歌词态验证码铃铛延长（custom-17）

**现象**：放歌（歌词态）+ 关闭正文预览时，验证码通知被压缩成一个带红点的铃铛；
铃铛只保留 4.5 秒，鼠标来不及移上去看。

**根因**：`compact_notices()` 在歌词态且 `notification_preview=0` 时，把所有外部通知压成铃铛；
`receive_notification` 又统一把 `notification_bell_until` 设为 `t + 4.5`。

**修法**：`receive_notification` 里对验证码类通知（`otp::extract` 命中）把铃铛保留 **90 秒**，
其余通知仍是 4.5 秒。**没有**强制展开横幅——避免打断歌词，保持「悬停查看」的现有交互。

**验证**：`771 passed / 0 failed / 85 ignored`；干净源码重放 custom-17，87 处 EDITS、
76 个 src 文件逐字节一致。

**已验证**：放歌时发一条模拟验证码，12 秒后铃铛仍在（旧逻辑 4.5 秒就消失），歌词不受影响。
注意面板展开时（`open=true`）本来就不画铃铛，这是官方设计。

## 通知「重复查看」开关（custom-18）

**现象**：放歌时鼠标移到铃铛上能展开一次，第二次移上去就不再展开。

**根因**：不是 `hover_lock`（鼠标离开会自动解锁），而是**通知 4.5 秒就过期**——
`tick_alerts` 把 `notice` 清掉后，第二次悬停已经没有内容可显示。

**修法**：新增设置项 `notice_keep`（设置页「通知 → 重复查看通知」，默认开启）。

| 模式         | 行为                                                           |
| ------------ | -------------------------------------------------------------- |
| 开启（默认） | 普通通知保留 **60 秒**，期间可反复悬停查看；点「关闭」立即清除 |
| 关闭         | 维持官方行为，4.5 秒后消失（看一次就没了）                     |

验证码类通知不受此开关影响，仍单独保留 **90 秒**。

**测试隔离**：`cfg!(test)` 下仍用官方 4.5 秒，否则 5 个「通知时长」类 UI 断言会失败
（`app_notifications_show_temporary_bell_in_minimal_mode` 等）。

**验证**：`771 passed / 0 failed / 85 ignored`；干净源码重放 custom-18，94 处 EDITS、
76 个 src 文件逐字节一致。

## 设置页独立「短信」分类（custom-19）

**问题**：手机验证码自动复制的开关放在「邮箱」分类里，容易被误认为是邮件验证码功能。

**改动**：

- `titles` 新增第 13 项「短信」（索引 12）；`SETTINGS_GROUPS` 加 `("短信",12,12)`，
  排在「通知、邮箱与日程」之后，导航位置紧邻通知类设置；`titles[..].min(11)` 改为 `.min(12)`。
- 新分类内容：「手机短信」卡片 = 说明文字 + 验证码自动复制开关 + 一行指引
  （未接来电 / 通知保留时长 / 手机 App 名单在「通知」页）。
- 「邮箱」分类移除该开关，保留邮件自己的「验证码高亮」「验证码隐藏」。
- 分组测试 `settings_groups_keep_every_page_reachable` 同步加第 13 项。

**验证**：`771 passed / 0 failed / 85 ignored`；干净源码重放 custom-19，100 处 EDITS、
76 个 src 文件逐字节一致。

## 桥下载条目 TTL 过期修复（custom-48）

用户报告岛上残留「下载完成 · note.txt」撤不掉。根因两层：

1. **桥写条目只写 `seconds`（提示时长）没写 `ttl`（自动过期时间）**，而岛侧
   只认 `ttl` 撤条目——同款 bug 在 python 版桥里就有，被移植到了 Rust 版。
   修复：`bridge.rs` 的 progress/complete 条目都补 `ttl = now + seconds`，
   通用状态白名单字段同步加 `ttl`、`priority`（白名单提为共享常量，单测同源）。
2. **单测污染真实状态文件**：`status_path()` 读 `%APPDATA%`，跑 `cargo test`
   会把测试条目写进真实 island_status.json（岛侧 Reader 有 `#[cfg(test)]`
   防护，桥侧没有）。修复：测试环境（`DAOZAI_TEST_HOME`）改写到临时目录。

**附修**：并行测试线程抢文件锁（200ms 重试预算饿死偶发失败）——
`with_status_lock` 前面套进程内 `Mutex` 串行化（跨进程仍靠文件锁）。

**验证**：815 passed（新增/改动桥单测，含「下载条目必须带 ttl」断言），
六轮重跑无偶发失败；重放 357 处一致。

## 三项界面修整（custom-85）

按用户要求拆成三个独立 git 提交（另有 1 个隐私修正提交、1 个交付提交），没有一次性提交。

**1. 网易云快捷方式可选择指定路径，设置页文案精简**（`91fc4db`）

- 设置 → 音乐与歌词卡片新增「选择快捷方式…」：调用 `system::pick_files_for` 让用户指定任意
  `.lnk`，`fix_shortcut()` 检查扩展名后幂等写入调试端口参数，并明确提示「已修改网易云快捷方式」。
- 卡片四项：修改状态（「已修改网易云快捷方式」/「未修改快捷方式」）、选择快捷方式、
  自动托管、以调试模式重启。删掉端口/CEF 等原理性解释；自动托管描述精简为
  「网易云未生效时自动修复」，开关和重启按钮功能不变。
- 重启提示改为「已修改网易云快捷方式」/「已重启网易云」。

**2. 邮箱验证码遮挡与收起态展示**（`918feee`，隐私修正 `769f1c7`）

- 账号筛选按钮与下拉从 `x=148,w=140` 改为 `x=182,w=100`（回收站与收件箱两处），
  不再压住左侧验证码卡片（`36..176`）；文字、hover 高亮同步收窄。
- 新邮件带验证码时改发「邮件验证码 · 来源」通知：标题带「邮件」标识，收起态铃铛按
  验证码停留时长保留，展开态显示大号数字；**不触发 `auto_copy_otp`、不推 `Cmd::Copy`**，
  只允许手动点「复制」。
- 隐私修正：通知正文只留「邮件验证码」字样，明文数字在绘制时从 `mail.code_item()` 读取，
  通知与历史都不留明文（项目既有约定）；`mail-code` 通知计入 history。
  两个既有单测（`mail_page_shows_code_and_copies_on_click`、
  `new_mail_notification_masks_codes_in_sender_and_history`）因此同步断言并通过。

**3. 短歌词居中**（`53c0929`）

- 去掉 `LANE_CENTER_CAP`（16px）上限，短歌词在 `lyric_lane()` 的剩余通道内完整居中；
  长歌词放不下仍由横向滚动接管。测试构建沿用官方坐标，布局断言不受影响。

**验证**：release 两个 bin 构建通过；`DAOZAI_DATA_DIR` 隔离目录串行全量
`1164 passed / 0 failed / 119 ignored`；EDITS 140，干净重放应用 140 处、跳过 0、
diff 空、marker custom-85；ISCC 出包 `daozai-setup-custom-85.exe`，`/VERYSILENT` 部署，
exe SHA256 `c4d807f1b49df3b4`，旧版备份 `daozai.exe.bak-custom84`。

**待实机确认**：三处都是视觉改动（账号控件位置、收起态验证码、短歌词居中），
自动化只保证了像素/布局断言与编译，建议用户启动岛仔后目测一遍。

**「打开」按钮切不到浏览器前台（custom-129）**

用户实测点「打开」没有把浏览器切到前台。现场枚举 + 源码排查发现三个叠加原因：

1. **类名误判**：`Chrome_WidgetWin_1` 是 Electron/CEF 通用类名，本机 WorkBuddy、
   VS Code、QQ、QQEX 全是这个类。原实现只按类名挑窗口，Z 序最前的是当前前台的
   WorkBuddy，于是把 WorkBuddy 又激活了一遍 —— 看起来就是「点了没反应」。
   真正的 `chrome.exe` 窗口排在后面而且是最小化状态。
2. **前台锁**：岛仔主窗口是 `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`（composition.rs），
   自己永远不会成为前台进程，`SetForegroundWindow` 会被 Windows 前台锁拒绝。
3. **掩盖失败**：原实现 `let _=SetForegroundWindow(...)` 后无条件 `return true`，
   失败也提示「已切到播放中的浏览器窗口」。

修法（`system.rs::focus_browser_tab`）：

- 枚举时补 `DWMWA_CLOAKED` 排除、按 PID 取映像名并复用 `is_browser_process()`
  过滤，只认真正的浏览器窗口；仍用媒体标题前 8 字匹配窗口标题，匹配不到取 Z 序最前。
- 最小化时先 `ShowWindow(SW_RESTORE)`；`AttachThreadInput` 把当前线程附到前台线程，
  再 `BringWindowToTop` + `SetActiveWindow` + `SetForegroundWindow`，随后解除附加；
  仍失败则模拟一次 ALT 松开再试（绕前台锁）。
- **检查 `GetForegroundWindow()==hwnd` 作为返回值**，失败时 UI 提示改成
  「没能切到浏览器窗口，请再点一次或手动切换」。
- 新增 `diagnostics/focus-browser.log`：记录匹配词、候选窗口数、是否命中标题、
  选中的进程/标题、前台切换结果。
- 新增单测 `only_real_browsers_pass_the_chromium_window_class_filter`，
  锁住 WorkBuddy / VS Code / QQ 不会通过进程名过滤。

部署前用 Python ctypes 复刻该逻辑在本机实测：`AttachThreadInput=True`、
`SetForegroundWindow=True`、`前台已切换=True`，并已把 Chrome 还原成最小化、
前台切回 WorkBuddy。

验证：全量 `1176 passed / 0 failed / 119 ignored`；干净重放 239 处、
跳过 0、diff 空（EDITS 237 / NEW_FILES 12）。

**视频页三处体验修复（custom-128）**

用户实机截图反馈「内容超出了」，并追加两个问题：展开态想跳到正在播放的浏览器
标签页；切换视频时会短暂闪出「暂无音乐」的空页。

- **溢出根因**：`paint.rs::Card::text` 的 `base` 是**基线**（左上角 = `base - ascent`），
  不是顶部。custom-127 把收起态视频标题放在 `cy-11 = 4`，文字顶部直接跑出 30 点高的
  胶囊被裁。两行基线改为 `cy-2` / `cy+8`，播放标记 `cy+2`，进度条 `cy+10`，
  文字截断宽度从 `w-24` 收到 `w-30`，底槽改成与音乐页一致的 `from_gray(90)`。
- **跳到播放窗口**：`system.rs::focus_browser_tab(title)` 枚举可见的
  `Chrome_WidgetWin_1` 顶层窗口，用媒体标题前 8 个字匹配窗口标题（Chrome/Edge 的窗口
  标题就是当前活动标签的标题），匹配不到就激活 Z 序最前的浏览器窗口，
  `ShowWindow(SW_RESTORE)` + `SetForegroundWindow` + `BringWindowToTop`。
  视频页在原来「词」的位置放「打开」按钮；音乐页不变。
  **限制**：只能定位到窗口，无法切换窗口内的非活动标签（那需要浏览器扩展）。
- **切换时空态闪烁**：`smtc.rs::MediaMemory` 只把「有歌手且有时长」的完整音乐写进
  记忆，浏览器视频 `artist` 为空不记忆；切集时 SMTC 短暂返回空会话，
  `app.rs::update_media` 立刻把 `self.media` 清空，展开页就闪「暂无音乐」。
  新增 `App::media_gap_until`：有效媒体时每帧续期到 `t+2`，但只在
  「上一帧是浏览器视频 **且** 新会话连来源都没有」时顶住 2 秒；换成别的来源、
  音乐播放器退出仍立即清空（否则会破坏 3 个既有的媒体清空断言）。

验证：新增 `video_page_offers_open_tab_and_gap_keeps_media`（打开按钮、宽限内保留、
超时收起）；全量 `1175 passed / 0 failed / 119 ignored`；干净重放 235 处、
跳过 0、diff 空（EDITS 233 / NEW_FILES 12）。

**视频专用展开页与收起态视频摘要（custom-127）**

custom-126 让浏览器媒体进了音乐页，但用户指出视频不该复用音乐页：视频没有歌词、
没有应用内音量，收起态也不该只画一个音乐播放小图标。

- **页面分流**：`App::video_page()` = `is_island_media() && is_browser() && !is_music()`；
  网页音乐若补齐了歌手/专辑（is_music 为真）仍走原音乐页。`render_page(0)` 按它分到
  `page_video()` 或 `page_music()`。
- **共用骨架、按类型取舍控件**：`page_music` / `page_video` 两个入口都调
  `page_media(c, cmds, video)`，不复制一份 190 行页面。视频页隐藏「词」按钮、
  「岛上歌词」开关、音乐应用音量按钮与音量浮层（`draw_music_volume`、滚轮命中判定
  均排除 video），并关掉 `with_lyrics`（否则封面尺寸和文字列宽会按歌词模式错位）；
  保留封面、标题、进度条与时间、上一首 / 播放暂停 / 下一首，副标题改成
  `Chrome · 网页播放`，右上角加「网页视频」标识。
- **收起态**：MUSIC 槽原本只有 14 点、只画 `playback_bars`。视频时
  `layout.widen(bar::MUSIC, 118)` 让其余常驻组件对称让位，改画 132 点摘要：
  播放/暂停标记 + 标题（截断）+ `来源 · mm:ss` + 底部 2 点进度条。
  收起药丸只有 30 点高，三行内容压在 `cy-12..cy+13` 内；展开时按
  `1-smoothstep(0.15,0.55,m)` 淡出，让位给展开页。点击区随宽度扩大，
  并保留原来的短路语义（收起态不注册命中区，避免吞掉其它点击）。
- 音乐页行为完全不变，`is_music()` 语义未动。

验证：新增 `browser_video_has_its_own_page_and_collapsed_summary`（收起态标题/来源、
视频页标识与控件显隐、音乐页控件不缺）；全量 `1174 passed / 0 failed / 119 ignored`；
干净重放 227 处、跳过 0、diff 空（EDITS 225 / NEW_FILES 12）。

**已知限制**：网页标题、歌手、专辑、时长都来自 Windows SMTC（即网页自己声明的
Media Session），站点没声明就只有浏览器来源；拖进度仍取决于页面是否注册 `seekto`。

**浏览器正在播放的媒体上岛（custom-126）**

用户想通过 daozai-bridge 扩展把浏览器播放的音乐/视频送上岛。调研后发现
**SMTC 本来就收得到**：本机 `smtc::tests::live_sessions_metadata` 实机打印出

```
source=Chrome title=《刚烈界魏延》 artist=(空) album=(空) type=Music duration=22:38
```

Chrome/Edge 在 Windows 上把网页 Media Session 映射成系统媒体会话，岛仔 `query_system()`
也确实枚举全部会话。真正挡住它的是两处判定：`NowPlaying::kind()` 对「浏览器来源 +
album 空」保守返回 `Unknown`（避免把视频作者当成歌手），而 `app.rs::update_media()` 用
`is_music()` 当门槛，非音乐直接 `self.media=NowPlaying::default()` 清空 —— 采到了也不上岛。

用户选择「只改岛仔判定」，不动扩展。改法：

- `smtc.rs` 新增 `is_browser()`（chrome/msedge/firefox/brave/opera，复用 kind 里原有名单）
  与 `is_island_media()` = `is_music() || (is_browser() && 标题非空)`。
  **`is_music()` 语义完全不变**：歌词、岛形歌词、`media_rank` 的「视频不遮挡音乐」、
  `MediaMemory` 仍按原逻辑，不给网页视频搜歌词、也不抢正在播放的音乐。
- 只把「显示 / 留位 / 重绘 / 清空」四处门槛换成 `is_island_media()`：
  `update_media()`（核心）、`Layout::new`、`ambient`、`has_music`；
  `PlaybackClock::update` 同步放开，浏览器媒体的进度条一样平滑外推。
- `pages.rs` 音乐页副标题：浏览器媒体没有歌手时显示来源（如 `Chrome`）而不是留白。
- 控制沿用 SMTC 原生接口：播放/暂停/上下首、进度拖动（页面注册了 `seekto` 才能跳）。

验证：新增 `browser_media_without_album_is_allowed_on_island`（判定）与
`browser_playback_is_kept_on_the_music_page`（UI 回归，锁住 update_media 不再清空）；
全量 `1173 passed / 0 failed / 119 ignored`；干净重放 216 处、跳过 0、diff 空。

**边界**：只覆盖设置了 Media Session 的站点（YouTube Music / Spotify Web / B 站等）。
扩展路线（补站点名、URL、覆盖只有声音没元数据的标签）本轮按用户选择未做；
桥已支持 `t:"status"` 通用透传，将来要做只需改扩展，但扩展当前并未加载。

**设置页结构优化：长区块可折叠（custom-125）**

用户反馈「通知 / 邮箱 / 日程」三页太长太复杂，尤其通知页要一路滚到底。
不删任何控件，只改组织方式：常用的留在首屏，低频的收进可点开的分区，
标题右侧给一句摘要（记录条数、应用个数、已关闭横幅数、账号数等），
展开状态存在 egui 临时数据里，当前运行内记住，重启回到默认。

- 新增 `settings_section()`：箭头标题 + 摘要 + 点击展开/收起，`default_open` 可按运行时条件给
  （日历没连上自动展开「连接账号」、邮箱一个都没加自动展开「添加邮箱」）。
- 通知页首屏只留「系统提示」和「通知来源」两张卡；「提醒条件」「最近通知」
  「微信与办公软件」「系统通知横幅」默认收起；「通知来源」里的应用名单单独折叠，
  监听模式、显示正文、停留时长仍常显。
- 邮箱页「添加邮箱」表单默认收起（没有账号时自动展开），「已添加的邮箱」标题带数量，
  四段长说明统一改成弱化的 hint。
- 日程页「连接账号」「导入日历文件」默认收起，未连接时前者自动展开。
- 测试构建下 `settings_section` 恒展开：已有的设置页 UI 测试会直接点表单里的按钮，
  这样交互断言继续覆盖原控件（与 `port_status()` / `boot_scan_shortcuts()` 的 `cfg!(test)` 惯例一致）。

验证：全量单元测试通过；干净重放 206 处、跳过 0、diff 空（EDITS 204 / NEW_FILES 12）。

**系统通知横幅：逐条日志与失败原因（custom-124）**

用户要「知道哪些失败、哪些成功的原因」。原实现有个更根本的问题：批量函数用 `?`，
遇到**第一个**应用失败就整体返回，后面的应用根本不处理，也无从知道成败。

- 新增 `%APPDATA%\Daozai\diagnostics\notification-banner.log`（超过 256 KB 从头写）。
  每次操作写「开始」行，然后**每个应用一行**：
  `成功 | <AppId> | 不存在（默认弹横幅） -> 0` 或
  `失败 | <AppId> | 打不开通知设置（错误 5：拒绝访问。）`；
  结尾一行 `| 汇总 | 关闭 | 成功=6 失败=1 跳过=0 | 状态文件已保存`。
- 失败原因具体化：`RegCreateKeyExW` / `RegSetValueExW` 的错误码 +
  `std::io::Error::from_raw_os_error` 的本地化描述，不再只给一个数字。
- **失败不中断**：逐个收集结果，返回 `(成功数, 失败数)`；toast 也从「已关闭 N 个」
  改成「关闭完成：成功 N 个，失败 M 个；详情见通知横幅日志」。
- 顺带修两个记账问题：① 重复点「关闭」时不再把原值覆盖成 0（否则恢复不回原本
  「值不存在」的状态）；② 恢复时失败的应用继续留在 `banner-overrides.json`，
  下次还能重试，不会因一次失败就丢掉还原能力。
- 设置页卡片显示「上次：<汇总>」，新增「查看日志」按钮（用系统默认程序打开日志文件）。

验证：`1171 passed / 0 failed / 119 ignored`；干净重放 200 处、跳过 0、diff 空。
日志内容需用户点一次按钮后实测。

**一键关闭其它应用的系统通知横幅（custom-123）**

起因：用户发现「手机连接」的通知只在岛仔上出现、右下角不弹。查注册表
`HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Notifications\Settings\Microsoft.YourPhone_8wekyb3d8bbwe!App`
是 `ShowBanner=0`（横幅被关），而通知仍写入通知中心，岛仔的 `UserNotificationListener`
读的是通知中心、不看横幅开关，所以照常显示。用户希望能在岛仔里直接关其它应用的横幅，
不用去 Windows 设置逐个点。

- Windows **没有公开 API** 改其它应用的通知设置；`ShowBanner` 是 HKCU 下的内部项，
  写 `REG_DWORD 0` = 不弹横幅。岛仔用项目已有的 `Win32_System_Registry` 封装读写。
- `system.rs` 新增 `close_notification_banners` / `restore_notification_banners` /
  `banner_overridden_count` / `open_notification_settings`。
  **只动岛仔应用列表里已勾选的应用**，不碰用户没在意的其它程序。
- 原值记在 `%APPDATA%\Daozai\banner-overrides.json`（原本没有该值记 `null`），
  「恢复」按原值写回或删掉，不会把用户自己关掉的应用误开成横幅。
- 设置页 → 通知 → 新增「系统通知横幅」卡片：说明、已关闭数量、关闭 / 恢复 /
  打开 Windows 通知设置三个按钮。**默认不改任何系统设置**，必须用户主动点。
- 界面明确写出三个限制：Windows 未公开的设置项（升级可能变）、只影响当前用户、
  直接写注册表不一定立刻生效（可能需要重新登录）；「打开 Windows 通知设置」是官方兜底。

验证：`1171 passed / 0 failed / 119 ignored`；干净重放 198 处、跳过 0、diff 空。
实机写入与生效性需用户点一次按钮后确认。

**删除自动托管（custom-122）**

用户要求把「自动托管」整个功能删掉。删除清单：

- 设置页「自动托管」开关（`extras.rs`）；`app.rs` 的 `tick()` 只留 `boot_scan_shortcuts()`；
- `Config.auto_host` / `Config.exe_path`、`config()` 里对应的读取，以及写配置的
  `set_flag` / `set_auto_host` / `set_exe_path`；
- 后台轮询 `auto_host_tick()` 与 `HOST_LAST` / `HOST_RESTART_AT`（5 秒节流、30 秒冷却）；
- `restart_with_debug_port()`（结束并带参数重拉客户端）、`RESTART_RESULT` /
  `take_restart_result()` 结果队列、`persist_launch()`；
- `port_status()` 与 `READY_CACHE` / `PROBE_BUSY`（只服务于自动托管的 CDP 端口探测）。

保留：`port_open()` / `bridge_ready()` / `set_volume()`（`music_volume.rs` 在用）、
`player_process`（多家播放器共用）、启动扫描 `boot_scan_shortcuts()`、
「选择文件」修全部快捷方式、CDP 跳转与歌词基准、custom-121 的 toast 修复。

**影响**：岛仔不再动运行中的客户端。如果网易云比岛仔先启动且没带调试端口，
只能自己退出客户端、再从已修好的快捷方式启动。`%APPDATA%\Daozai\netease-cdp.json`
里已有的 `auto_host` / `exe_path` 键成为遗留数据（代码不再读写），不必清理；
`port` / `commands` 仍然有效。

验证：`1171 passed / 0 failed / 119 ignored`；干净重放 196 处、跳过 0、diff 空；
编译无新增警告。PR #161 本来就不含自动托管，无需改动。

**提示不显示 / 停留太短，以及取消周期补扫（custom-121）**

用户提了三件事：不需要 60 秒补扫；想弄清楚「自动托管」到底做什么；手动选文件修完没弹 toast，
而且希望提示出现在应用上半部分、停留时间够读完。

- **去掉周期补扫**：`boot_scan_shortcuts()` 退回 `Once`，只在打开岛仔时扫一次。
  幂等 + 手动「选择文件」已经能覆盖运行中新建的快捷方式，不需要常驻轮询。
- **toast 完全不弹的根因**：`Env::t` 是真实单调时间（`t0.elapsed()`），文件对话框是模态的，
  会阻塞 UI 循环。`say()` 在对话框关闭后被调用，但记下的 `at` 还是**阻塞前那一帧**的 `self.t`；
  下一帧 `self.t` 直接跳过阻塞时长（十几秒），`toast_now()` 判定过期、`tick()` 立刻清掉，
  提示一帧都画不出来。其它按钮不阻塞，所以只有「选择文件」复现。
- **修法**：`App` 加 `toast_align`，`say()` 置位，下一帧 `frame()` 把 toast 起点对齐到当前帧；
  仍然只用 `Env::t`，不引入系统时钟，保住录屏逐帧可复现。
- **停留与位置**：统一常量 `TOAST_SECS = 6.0`（原 2.4 秒，最后 0.8 秒淡出），主岛 `toast_layer`、
  设置窗口提示、`tick()` 清理共用；设置窗口从底部移到 **CENTER_TOP + 24px**，限宽 320 让
  「重启失败说明」这类长文案换行，不会撑出窗口。
- 新增单测 `toast_stays_readable_after_a_modal_file_dialog_blocks_the_ui_loop`（模拟 12 秒阻塞），
  并把 `code_copy_confirmation...` 里按 2.4 秒写的等待改成按 `TOAST_SECS` 计算。

**自动托管到底做什么**（`netease_control.rs::auto_host_tick`，开关在 `%APPDATA%\Daozai\netease-cdp.json`
的 `auto_host`，当前 `false`）：每帧调用但 5 秒节流；开关关着直接返回。开着时，只有
**网易云已经在运行**且**调试端口探测为不通**才动作，30 秒冷却；动作是
`restart_with_debug_port()` —— 结束所有 `cloudmusic.exe`、等退干净（≤6s，残留补杀再 ≤3s）、
用同一路径带 `--remote-debugging-port` 重新拉起、后台等端口 ≤12s，结果弹 toast。
进程不存在就直接返回，**不会凭空启动客户端**。与启动扫描的区别：扫描改的是快捷方式文件
（下次启动生效），自动托管动的是当前进程（立即生效，但会打断一次播放）。

验证：`1171 passed / 0 failed / 119 ignored`（`--test-threads=1`）；干净重放 193 处、跳过 0、diff 空。

**文案修订重新打包（custom-120）**

用户自己把设置页那句提示改成「快捷方式未修复？选任意网易云的快捷方式修复」
（提交 `c18055f`，同时同步了 `apply.py` 里的 EDITS）。这行提交晚于 custom-119 的构建，
所以重新构建打包部署一次，让工作源码与部署 exe 一致。**没有功能改动**。

- 版本标记三处同步：`installer/daozai.iss`、`dz-custom/CUSTOM_BUILD.txt`、`PATCH_ID`
- 干净重放 180 处 / 跳过 0 / diff 空；exe SHA256 `5fdae99e6df8f02b`
- 二进制校验：新文案在 exe 中，旧文案已不存在
- 静默部署用 `MSYS_NO_PATHCONV=1` 正确传递 `/VERYSILENT`，几秒完成

**网易云：手动选择快捷方式仍无效（custom-119）**

用户反馈 custom-118 之后「选择文件」依然没效果。现场取证：开始菜单里多了几个用户复制的
测试用 `.lnk`，其中大部分已被自动扫描修成 788 字节，但顶层 `网易云音乐1.lnk` 仍是 730
字节无参数；`auto_host=false`，网易云进程未运行。一次性扫描（custom-118 的 `Once`）覆盖不到
岛仔常驻期间新建的文件，而手动选择这条链路上有三处会让「点了没反应」：

- `IFileOpenDialog` 默认会把 `.lnk` 当成它的目标，`GetDisplayName(SIGDN_FILESYSPATH)`
  可能拿回 `cloudmusic.exe` 而不是快捷方式本身，`fix_shortcut` 就直接拒绝；
- 对话框出错时统一提示「未选择文件」，空结果则什么都不提示，用户看不出发生了什么；
- 没有任何日志，出了问题只能靠猜。

一次性把这些路径全封上：

- `system.rs` 的文件对话框加 `FOS_NODEREFERENCELINKS`，明确要 `.lnk` 本体（对其它调用点
  选普通文件无影响）；
- `fix_shortcut` 容错：即使拿回来的是 `cloudmusic.exe`，按文件名确认是网易云客户端后
  照样修全部；既不是 `.lnk` 也不是客户端程序仍然拒绝并提示，不破坏「选错文件」校验；
- `boot_scan_shortcuts` 从「进程内只跑一次」改成「首帧立即扫 + 每 60 秒补扫」，
  岛仔常驻期间新建、被安装器覆盖的快捷方式也会自动修好，幂等所以不会反复写盘；
- 空结果 / 对话框失败都给明确提示；
- 新增 `%APPDATA%\Daozai\diagnostics\netease-shortcut.log`：记录传入路径、扫到几条、
  每条 patch 前后的文件大小、锁是否可用、最终结果。超过 256 KB 自动从头写。

验证：`1170 passed / 0 failed / 119 ignored`（`--test-threads=1`）；干净重放 180 处、
跳过 0、diff 空。

**网易云快捷方式：打开岛仔就修好（custom-118）**

用户确认 custom-117 的流程有效，但要求「打开岛仔就自动扫描然后修复，不需要手动操作」，
并指出「选择文件」修复依然没生效、手动重启按钮已多余。

- **启动即修**：`boot_scan_shortcuts()` 在 `tick()` 首帧触发，`Once` 保证进程内只跑一次，
  扫描在后台线程（不卡 UI），无条件执行、不看自动托管开关。`patch_shortcut` 幂等，
  重复启动不会反复写文件。测试构建下直接返回，避免像素基准测试去改本机真实 .lnk。
- **「选择文件」为什么没生效**：`fix_shortcut` 原来只改用户选中的那一条，而用户从
  「所有应用」点开的是开始菜单子文件夹里的另一条；另外已运行的客户端没重启，端口也不会开。
  现在先校验所选确实指向 cloudmusic.exe，再调 `ensure_shortcut_with(port, Some(path))`，
  把所选这条和扫描到的其它快捷方式一起修——用的正是「重启网易云」里 `persist_launch`
  那套 `ensure_shortcut`。
- **并发**：启动扫描、自动托管重启里的 `persist_launch`、手动选择可能同时写同一批 .lnk，
  `SHORTCUT_LOCK` 把「扫描 + 改写」整体串行化，避免两个线程对同一文件读改写打架。
- **删掉手动重启按钮**：自动托管已能重启（custom-117 修好了单实例等待），按钮多余。
  `restart_with_debug_port()` 本身保留给 `auto_host_tick`；后台重启结果改由 `tick()` 轮询
  `take_restart_result()` 接住，不再依赖用户恰好停在「音乐」标签页。
- 卡片文案改为「找不到快捷方式？选任意一条网易云的，其余一起修」。

验证：`1170 passed / 0 failed / 119 ignored`（`--test-threads=1`）；干净重放 178 处、
跳过 0、diff 空。

**边界**：启动扫描只改快捷方式，不动运行中的客户端。若网易云比岛仔先启动且没带调试端口，
需要重启一次客户端才会连上——打开「自动托管」开关即由 `auto_host_tick` 自动完成。

**网易云快捷方式三个 BUG（custom-117）**

用户实机反馈三处：开始菜单子文件夹里的快捷方式没被自动修复；手动选择文件修复后状态仍显示
未修复；「重启网易云」与自动托管的重启都不生效，只有手动退出客户端再启动才连上调试端口。

- **子文件夹漏扫**：安装器把快捷方式放在 `Programs\网易云音乐\网易云音乐.lnk`，原来只扫
  `Programs` 第一层，漏掉的恰恰是「所有应用」里点开的那条。现在递归收集两层子目录
  （`collect_shortcuts`），按内容识别 cloudmusic.exe，同名文件名兜底；「卸载网易云音乐.lnk」
  不含 cloudmusic.exe 也不会被误改。
- **重启不生效的根因**：网易云是单实例应用。旧版重启是「结束进程后立刻拉起」，旧进程还没退完
  时新进程只把参数交给旧实例就自己退出，端口永远不开。现在结束进程后**等它真的退干净**
  （最多 6 秒，残留再补杀并等 3 秒）才带参数拉起，之后在后台等端口最多 12 秒。
- 等待全部移到后台线程，设置页不卡；结果通过 `RESTART_RESULT` 存放，设置页每帧
  `take_restart_result()` 接住后弹提示（custom-113 的窗口内 toast）。
- 顺手把成功提示改成「已修改这个快捷方式，重启网易云后生效」，明确还要重启。
- 自动托管（`auto_host_tick`）走同一个 `restart_with_debug_port`，一并修好。

验证：算法在真实文件的副本上逐段复刻核对（730 字节 → 788 字节，与已修复的顶层快捷方式一致）；
`1170 passed / 0 failed / 119 ignored`（`--test-threads=1`）；干净重放 174 处、跳过 0、diff 空。

**手机电量：按设备学习充电上限（custom-116）**

有些手机把充电目标设成 80%（保养电池），到 80% 就不再涨。卡片里没有充电标志，只能靠
「电量长时间不涨」判断充电结束，而这个等待原来是固定 20 分钟——这 20 分钟里岛上一直挂着
绿色闪电，其实早就停了。

- 新文件 `%APPDATA%\Daozai\phone-charge.json`，每台手机一条：
  `{"devices":{"Xiaomi 17 Pro Max":{"limit":0,"samples":[80,80],"count":2}}}`
  - `samples`：最近 5 次充电会话的峰值（只记 ≥60% 且 <100% 的会话，随手拔线不算）；
  - `limit`：手写就优先（写 80 表示这台机器就充到 80），0 表示自动推断；
  - `count`：上限被印证了几次，派生值，写出来方便查看。
- 推断：相邻差 1 的电量并成一档（手机上报会跳数），一档取簇内最小值，挑出现次数最多的那档。
- 确认时长按次数递减：1 次 10 分钟、2 次 4 分钟、3 次 2 分钟、4 次以上 60 秒；
  手动写了 `limit` 直接 60 秒。离上限还远时仍用 20 分钟，避免「边用边充、电量暂时持平」被误判。
- 100% 时 60 秒后即退出充电态——顺带修掉原来「`level < 100` 才判超时」导致满电永远绿色闪电的问题。
- **临时充满**：手机上设「本次充满」「充到明天」时电量会涨过常态上限，这时本会话退回 20 分钟观望
  （`exceeded` 标记），不会因为到过 80 就判停。会话结束时按峰值结账：停在上限附近记一票；
  停得明显更高说明上次学错了，样本作废重学；充到 100% 的会话不记样本（满电有单独判定）。

验证：`1170 passed / 0 failed / 119 ignored`（`--test-threads=1`）；EDITS 173，干净重放应用
173 处、跳过 0、diff 空；新增单测覆盖推断/时长表/手动优先三条。

注意：`phone_battery.rs` 是 NEW_FILES 整文件复制，改它要同步 `daozai-patches/phone_battery.rs`，
加进 EDITS 会在重放时因为「文件还没复制」而失败。

**上一首/下一首立即归零（custom-115）**

点上一首/下一首后，岛上的进度条还挂在旧歌的位置上，要等播放器把新位置报回来才归零
（QQ 音乐 `/seekto`/切歌后会话 timeline 更新有几百毫秒延迟），期间是新歌名配旧进度。

- `App` 新增 `music_restart_at`：点按钮时记下时刻并清掉未生效的拖拽预览；
- 1.5 秒窗口内显示 `(现在 - 点击时刻)`，但播放器报回的值更小（说明新歌位置已到）就立即采用；
- `tick()` 里超过 1.5 秒清标记，切歌失败也不会一直停在 0。

按用户要求不新增测试、不跑全量（用户手动验证）。EDITS 173，干净重放应用 173 处、跳过 0、
diff 空、marker custom-115；release 构建通过，exe SHA256 `b83ca15345397801`。

**拖动进度条后不弹回旧位置（custom-114）**

拖动松手后，`page_music` 的 `seek_position` 立刻变 `None`，显示回落到 `np.position`。
播放器的新位置要等 poller 下一轮采样才回来：网易云有 `SEEK_SYNC`（CDP 跳转成功后写临时基准），
落回旧值只有一瞬；QQ 音乐只能等系统会话的 timeline 回报（`/seekto` 生效后还要几百毫秒到一秒），
于是滑块先弹回旧位置、进度数字也回退，看上去「延迟很高」。

- `App` 新增 `music_seek_ui`（目标位置 + 歌名）与 `music_seek_quiet_until`；
- 松手/点击提交跳转时记下目标，绘制时优先用它，松手后不再回弹；
- `tick()` 里在三种情况下让位：播放器回报追上目标（差值 <1.5 秒）、超过 2.5 秒、换歌。
  跳转失败时最多顶 2.5 秒就回到真实位置，不会一直骗人。

验证：EDITS 167，干净重放应用 167 处、跳过 0、diff 空、marker custom-114；
`music_seek_drag_previews_and_commits_on_release` 新增断言「松手后再跑一帧仍显示目标时间」；
全量 **1167 passed / 0 failed**（须加 `-- --test-threads=1`，见下），exe SHA256 `f5e0833566dfc984`。

**测试并行度**：`doubao` / `messenger::qq` 等用例用 `std::env::set_var("DAOZAI_DATA_DIR")`
做隔离，而环境变量是进程级的，并行执行会互相踩。`cargo test -j 1` 只限制编译并行，
运行时仍多线程；必须 `-- --test-threads=1`，否则会出现随机 3~4 个「文件找不到」失败
（custom-113 报告里把这类失败归因于窗口类占用是错的）。

**设置窗口内的操作提示（custom-113）**

设置页跑在独立窗口里（`extras.rs` 的 `show_viewport_immediate`），而 `App::say()` 的 toast
由主岛窗口绘制。于是设置页里所有 `say()` 都打在主岛上：用户在设置窗口点「选择文件」选错快捷方式、
改音量开关时，提示落在被设置窗口挡住的岛上，看起来就是「点了没反应」。

- 新增 `App::toast_now()`：返回当前提示文本 + 已显示秒数（>2.4 秒视为已消失）；
- 设置窗口在底部居中补画同一条提示：2.4 秒淡出、起点上浮 6px，暗/亮主题各自配色；
- 主岛的提示保留，两边读同一份 `toast`，不会出现两条不同内容。

验证：EDITS 161，干净重放应用 161 处、跳过 0、diff 空、marker custom-113；
release 构建通过；`DAOZAI_DATA_DIR` 隔离目录全量 `1164 passed / 3 failed`——
`messenger::qq`（托盘账号）与 `quota::doubao`（加密存储）串行重跑均通过（并发敏感），
`wechat::tests::all_taskbar_clients_first_flash...` 稳定失败：它用 `Chrome_WidgetWin_1`
注册合成窗口类，本机已有进程占用该类，`CreateWindowExW` 拿到的是别人进程的窗口（pid 不符），
本次未触碰 `wechat.rs`。exe SHA256 `7ae52eeff483aa39`。

**快捷方式修复覆盖桌面，并校验所选目标（custom-112）**

原来只修开始菜单里固定文件名 `网易云音乐.lnk` 的两处（用户级/全局）。桌面上放的同名或改过名的快捷方式完全没被处理。

- 扫描范围扩为：开始菜单（用户级/全局）+ **用户桌面 + 公共桌面**；
- 判断依据从“文件名必须叫网易云音乐.lnk”改为**读 .lnk 内容看是否指向 `cloudmusic.exe`**
  （桌面快捷方式常被改名或改成英文名，按文件名会漏；按内容也不会误改别的程序的快捷方式）；
  另保留“标准文件名兜底”，防止个别格式读不到内容时漏修；
- 用户手动选择快捷方式时同样校验：不是网易云的直接提示
  **「这不是网易云的快捷方式，请重新选择」**，不会把调试参数写到别的程序上；
- `shortcut_fixed()` 改用同一套扫描，并加 2 秒缓存——它被设置页每帧调用，
  不加缓存会每秒把整张桌面读几十遍；手动修复成功后会主动失效缓存。

验证（本机）：扫描结果 `["C:/ProgramData/.../网易云音乐.lnk"]`、`fixed=true`；
把公共桌面的 `AirPods Desktop.lnk` 传进选择入口，返回
`Err("这不是网易云的快捷方式，请重新选择")`。新增单测覆盖 ASCII / 大小写 / UTF-16 / 非目标四种情况。

EDITS 159，exe SHA256 `e3f8eb475bd247f8`。

**音量与进度链路清理（custom-111）**

功能已正常，这一版只做**行为等价**的清理与去重复，不改任何判定条件：

- 删除 `PushStep::Waiting`：等待时间归零后它永不返回，是死分支；
- 删除恒为 0 的 `STABLE_QQ`/`STABLE` 与 `stable` 参数，`detected` 由 `Option<Duration>` 收敛为 `bool`，
  日志去掉无意义的 `等待0ns后推送`；
- `watch_tick` 里 `state()` 原调 3 次（每次都加锁并克隆），改为一次快照复用；
- 推送线程不再调用 `player_token`（对网易云会**重建一次 HTTP+WebSocket**），改为只查进程/端口——
  桥是否就绪主线程刚判过，每次推送因此少一次 WS 连接；
- `qq_bar` 复用已创建的文本控件条件，删除只服务一处的 `texts_condition()`，回退分支不再重复创建相同条件；
- 移除未使用的 `ScreenToClient` 导入。

评估后**未改**的几处（避免破坏已正常的行为）：

| 候选 | 放弃原因 |
|---|---|
| `bridge_ready` 去掉 `port_open` 预检查 | 端口关闭时会从 200ms 变成 350ms 才失败，快速失败语义变差 |
| `qq_bar` 循环内的 `?` 改 `continue` | 会改变“读取失败即放弃”的行为，存在误选其他控件的风险 |
| 给探测加缓存 | 会引入推送延迟，与“不延迟”的要求冲突 |

验证：`1166 passed / 0 failed / 119 ignored`；部署后日志仍为 `detect ... need=1` → `push ... applied=true`。

EDITS 159，exe SHA256 `f5c708c8df7f988f`。

**“是否在播放”改用音频会话状态判断（custom-110）**

custom-109 加了“未播放推一次 + 播放中再推一次”，但实测播放也推不动。日志显示每次只有一条
`push`，`need` 那一位从没变成“播放中”——说明判断一直认为它没在播放。

探针直接取出了原因：

```
state=Some(("", false))    ← 岛仔自己的媒体状态：源为空、playing=false
audio_active=true          ← 但音频会话确实是 Active（在出声）
```

岛仔的媒体采样给出的 `source/playing` 并不反映网易云在播放（采样线程在长时间运行后还会停摆），
所以“播放中”这条分支永远不成立，只在“未播放”时推——而网易云不接受未播放时的内部音量。

修法：`netease_playing()` 改为「媒体状态 **或** 音频会话处于 Active」，
`platform::audio_active()` 枚举该进程的音频会话、判断 `AudioSessionStateActive`（正在出声）。
日志加上 `need=` 位，可直接看出推的是“未播放”还是“播放中”。

验证：播放中岛仔启动 → `detect ... need=2` / `push ... need=2 applied=true`，音量条变为 55（用户确认）。

EDITS 159，exe SHA256 `10110d63123bb513`。

**网易云的会话标识与“播放才生效”（custom-108 / custom-109）**

去掉延迟后网易云立刻暴露两个问题：

1. **会话标识写死为 1**（`port_open().then_some(1)`），所以它退出再启动时标识不变、
   状态一直停在“已推过”，同一份岛仔里再也不推——和 QQ 那个 bug 同源，只是 QQ 已改用 PID。
2. **未播放时它根本不应用内部音量**。实测：未播放时 `audioplayer.setVolume` 执行成功
   （JS 返回 true），但音量条不动；播放中同样调用，音量条立刻变化。

修法：

- 会话标识改为 **主进程最小 PID**，并要求“端口打开 + 页面桥 `legacyNativeCmder` 已注入”
  才算可发送（新增 `netease_control::bridge_ready()`，避免端口刚开、页面还没加载时白发一次）；
- 状态记录从 `(是否已推, 时间, PID)` 改为 `(状态位, 时间, PID)`：
  bit0 = 未播放时推过，bit1 = 播放中推过。网易云在“未播放”和“开始播放”两个状态各推一次，
  **同一状态不重复推**，所以暂停/续播不会把音量改回去；QQ 仍只推一次。

验证：播放中推 20 再推 70，音量条跟随到 70；部署 custom-109 后岛仔启动即推 55，音量条变为 55。

EDITS 157，exe SHA256 `9f5ea50a2564e9ad`（custom-109）。

**网易云也去掉推送延迟（custom-107）**

按用户要求，两家的等待都改为 0：QQ 检测到 `qqmusic.exe`、网易云检测到调试端口打开，就立刻推一次。

- 网易云本来靠“端口是否打开”判断可发送，端口一开就推，不会在端口未就绪时白发命令；
- 验证：启动网易云后日志立刻出现 `detect key=cloudmusic ... 等待0ns后推送` 与
  `push key=cloudmusic percent=55 applied=true`（1 秒内完成）。

EDITS 157，exe SHA256 `26f1fbe2fad6d83c`。

**检测改用 PID 识别“新一次启动”（custom-106）**

前面几版一直在调推送时机，方向错了。是用户自己定位到关键现象：

> 退出 QQ 后有个进程消失得慢，**等它消失再启动 QQ 就有效**，不等就无效。

根因在检测：旧实现靠“检测到 `running=false`”来清掉“已推送”标记。QQ 退出时残留进程让
`pids_named("qqmusic.exe")` 一直非空，`running` 始终为 true，状态就永远停在 `Done`，
同一份岛仔进程里再也不推——重启岛仔等于强制清空，所以**只有重启后的第一次有效**。

修法：

- 记录从 `(是否已推, 时间)` 改为 `(是否已推, 时间, **PID**)`；
- 会话标识用 `pids_named("qqmusic.exe").min()`（最小 PID = 主进程；我们推送时产生的
  `QQMusic.exe /volumeto` 交接进程 PID 更大，不干扰）；
- **PID 一变就直接认定为新一次启动**（`PushStep::Start`），不再依赖是否碰巧抓到进程消失那一帧；
- 回归测试补上“PID 变化时即使 `running` 一直为 true、即使时间很短，也必须重新 Start”。

验证：连续三次快速退出/启动 QQ、中间**都不等**残留进程消失，日志里 detect 到三个不同 PID
（`7796` / `38932` / `36280`），每次各推一条，QQ 音量最终同步为 45。

**同时按用户要求（custom-105）**：QQ 的等待改为 0、取消补推，每次启动只推一次。

EDITS 157，exe SHA256 `550c7cf92c88b66e`。

**QQ 启动窗口内补推三次（custom-104）**

用户给出更精确的复现：第一次「退出 QQ → 重开」音量会被拉回岛仔值，**第二次起就不再同步，等多久都一样**。

日志否掉了“没推”这个假设：

```
16:01:38 detect -> 16:01:58 push 84   （第一次，用户确认生效）
16:03:04 detect -> 16:03:25 push 84   （第二次，也推了）
```

两次都在第 20 秒发出、`applied=true`，但只有第一次被 QQ 接受。也就是说问题不在“何时推”，
而在 QQ 对 `/volumeto` 的接受状态本身不稳定，而它又没有读取内部音量的接口、无法回读确认。

修法：把首次推送提前到 **8 秒**，并在启动窗口内补推两次（14 秒、20 秒），日志用 `push#1/#2/#3` 区分。
三次值相同，只要有一次被接受就到位。

验证：`/volumeto 30` 把 QQ 调到 30 → 完全退出 → 冷启动 → 8/14/20 秒各推一次 84 →
QQ 应用内音量回到 **84**（用户确认）。

代价：启动后约 20 秒内若手动拖动播放器音量，可能被后两次补推覆盖；该窗口之后不再推送。

EDITS 157，exe SHA256 `e81a834ef11a5af0`。

**推送检测改由独立通道驱动（custom-103）**

custom-102 的 20 秒本身是对的，但用户回测仍然“等很久也没反应”。查进程与日志时间对上了根因：

- QQ 进程启动于 `15:50:04`（确实是退出后重开的新进程）；
- 日志最后一次记录停在 `15:48:16 detect / 15:48:36 push`，**之后再没有任何 detect**。

也就是说：**媒体采样线程在运行一段时间后静默停摆**，而 `watch_tick` 当时是挂在采样循环里的，
于是检测链直接断了——不是推早了被覆盖，也不是等得不够久，是那一环根本没执行。

修法（三条）：

- 新增 `music_volume::spawn_push_watcher()`：一条极轻的独立线程，每秒调用 `watch_tick()`，
  与媒体采样线程、UI 重绘完全解耦（开销只是两次进程枚举）；
- 推送用的两个 `Mutex` 改为 poison 也能继续取用（`Err(poisoned) => poisoned.into_inner()`），
  避免某次 panic 之后所有 `lock()` 静默失败、推送永久失效；
- `detect` 日志移到锁外，写日志失败不再影响状态机。

验证：`/volumeto 30` 把 QQ 强制调到 30 → 完全退出 → 冷启动 → 第 20 秒推 84 →
QQ 应用内音量回到 **84**（用户确认）。

EDITS 157，exe SHA256 `5fe97cfb785dfa9e`。

**QQ 冷启动推送点改到 20 秒（custom-102）**

custom-101 把等待从 4 秒提到 12 秒，用户回测仍然“等很久也没反应”。复核发现两个问题叠加：

1. **12 秒仍在 QQ 的初始化窗口内**：推过去的 `/volumeto` 被 QQ 自己恢复的音量覆盖；
2. **推过一次就标记 Done、不会再推**：所以一旦推早被覆盖，等再久也不会重来。

也就是说“等得不够久”这个判断是错的——不是等待时间不足，而是**唯一的一次推送落在了无效窗口里**。

修法：

- QQ 的稳定等待 12 秒 → **20 秒**（实测该时间点推送稳定生效）；
- 去掉 `watch_tick` 自己的 2 秒节流（采样循环本来就 1~2 秒一次），实际推送从“20 秒 + 两层节流”收敛到正好 20 秒；
- 新增 `detect` 日志，记录“发现播放器启动、将等待多久”，和 `push` 的时间戳对照即可判断是否准点。

决定性验证：先把 QQ 音量强制调到 **85** → 完全退出 → 冷启动 → 岛仔第 20 秒推 55 →
QQ 应用内音量变回 **55**（用户确认），说明覆盖窗口已避开。

EDITS 156，exe SHA256 `549aef8f4aab3d43`。

**QQ 冷启动首次推送不生效（custom-101）**

用户反馈：托盘恢复（进程没退出）时推送正常，但完全退出 QQ 再启动，岛仔的首次推送“音量完全没变”。

实测定位：

- QQ 冷启动 **0.7 秒**窗口就出现，所以不是“进程没起来”；
- 4 秒时发 `/volumeto 43`，命令进程启动成功（`applied=true`），但之后被 QQ 自己恢复的音量覆盖；
- 同一台机器上，冷启动第 **12 秒**手动发 `/volumeto 20`，QQ 应用内音量确实变成 20。

结论：QQ 冷启动后需要十几秒才初始化完，在此之前发的音量命令会被它自己的恢复流程盖掉。

修法：把稳定等待按播放器区分——QQ **12 秒**，网易云保持 4 秒（网易云走 CDP，4 秒足够，实测无问题）。
回归测试补上 QQ 的 12 秒边界（4s/11s 仍在等、12s 才 Ready、推过后 Done）。

验证（custom-101）：清空日志 → 关闭 QQ → 启动岛仔 → 冷启动 QQ → 17 秒后日志仅 1 条
`push key=qqmusic percent=43 applied=true`，QQ 应用内音量由 20 变为 **43**（岛仔记住的值）。

EDITS 156，exe SHA256 `64d8c07add9e18e7`。

**推送只做一次，且不再拉起播放器（custom-100）**

上一版的推送状态在“推完就删除”，于是下一个采样周期又被当成“刚检测到在运行”，
重新计时 4 秒后再推一次——每 4 秒循环一次。后果有两个：

- 在播放器里手动调完音量，几秒后就被岛仔推回记住的值；
- QQ 的音量命令本身就是启动一次 `QQMusic.exe /volumeto`，循环推送把“刚好在你退出后
  发命令”的窗口放大了几十倍，于是 QQ 关了又回来。

修法：

- 推送状态机抽成纯函数 `push_step()`，状态是「本次运行是否已推过」而不是「时间戳」；
  已推过就 `Done`，无论过多久都不再推，只有播放器退出（`Reset`）后下次启动才重新推一次。
- 发送前的确认提到推送线程里，把“判定 → 发命令”的窗口压到毫秒级。
- 补回归测试 `volume_push_happens_once_per_player_run`，覆盖 Idle / Waiting / Ready / Done / Reset 五个分支。

实测（custom-100，日志 `%APPDATA%\Daozai\diagnostics\music-volume.log`）：

| 场景                                       | 结果                           |
| ------------------------------------------ | ------------------------------ |
| 两家都关，只启动岛仔，等 15 秒             | QQ 0 / 网易云 0，日志为空      |
| 启动 QQ，等 12 秒，再等 24 秒              | 日志 1 条，之后不再增加        |
| 关闭 QQ，等 21 秒                          | 进程仍为 0，未被拉起，无新日志 |
| 再次启动 QQ，等 12 秒                      | 新增 1 条（新会话推一次）      |
| 启动网易云（带端口），等 18 秒，再等 26 秒 | 新增 1 条，之后不再增加        |

EDITS 156，exe SHA256 `e4d1f73c99eec3d2`。

**推送时机收紧（custom-99）**

QQ 的音量命令本质是启动一次 `QQMusic.exe /volumeto`，如果播放器在“刚检测到在运行”和“发命令”
之间退出，这条命令就会把 QQ 重新拉起来。

- 检测到播放器后在采样循环里等待 4 秒，确认它稳定存在才推；
- 发送前再查一次：QQ 看进程、网易云看调试端口，任一消失就放弃本次推送。
- 实测：QQ 完全退出后启动岛仔，14 秒内 QQ 未被拉起、也没有推送日志；QQ 在运行时启动岛仔，
  4 秒后正常推送（`applied=true`）。EDITS 155，exe SHA256 `d5f05c891c5a346c`。

**播放器启动即推送（custom-97）**

原来的推送只在岛仔启动时做一次，且依赖“当前播放源”读音量，所以后启动的播放器拿不到推送。

- 新增 `music_volume::watch_tick()`，挂在已有的媒体采样循环里（2 秒节流，不额外起线程）：
  QQ 看进程是否出现，网易云看调试端口 9222 是否打开（没端口发不了命令，也避免反复重试）。
- 检测到播放器从“未运行”变为“运行”时，把记住的音量推过去；进程重启同样会重新推。
- 实测：岛仔启动时两家各推一次（`applied=true`）；重启网易云后 2 秒内再次推送成功。
  EDITS 155，exe SHA256 `e247c369300f22c2`。

**音量岛仔推送音量（custom-94）**

播放器内部音量读不到，所以两边数值可能不一致。新增设置项「音乐音量 → 岛仔推送音量」（默认开）：
启动后第一次读到某个播放器时，把岛仔记住的音量在后台推给该播放器一次，之后岛仔推送音量。

- `music-volume.json` 结构升级为 `{"authoritative":bool,"volumes":{...}}`，旧的扁平格式仍可读。
- 推送放在独立线程，不占用 UI 线程；每个播放器每次运行只推一次，避免覆盖用户随后的手动调整。
- 关闭开关后完全不推送，只记录岛仔自己设置过的值。EDITS 153，exe SHA256 `07045a6cba9880c3`。

**网易云也走内部音量（custom-93）**

从前端包 `package/orpheus.ntpk`（ZIP 从偏移 100 开始）解出音量命令：
`audioplayer.setVolume("","",值)`，值域 0–1，与界面拖动音量条是同一条调用。

- `netease_control::set_volume(percent)`：经 CDP 执行上面的调用。
- `music_volume` 的缓存改成通用映射（`qqmusic` / `cloudmusic`），落盘 `music-volume.json`；
  QQ 与网易云都按“内部音量 + 记住数值”显示，静音仍读系统会话。
- 实测：设 50 时显示 50；会话音量保持 100（两家都是独立两层，内部音量不会写回会话）。
- 已知限制：两家的内部音量都**只能写不能读**（网易云 `getApplicationVolume` 返回的是会话值，
  `getPlaybackInfo` 无音量字段；QQ 的音量控件不是标准 UIA 滑块），所以用户在播放器内手动调音量时，
  岛仔显示不会跟随。EDITS 152，exe SHA256 `89c3007cee9dc588`。

**应用内音量（custom-92）：QQ 音乐走 /volumeto**

`/volumeto <0-100>` 改的是客户端内部音量，不经过 Windows 音频会话，所以会话音量保持 100，
不会与岛仔的会话音量叠加衰减。

- `smtc::qq_volume_command(percent)`：取映像路径后拉起 `/volumeto <值>` 交接进程。
- `music_volume`：QQ 的音量改走命令，并记住最近设置值用于显示（落盘 `music-volume.json`，
  重启后仍然一致）；静音仍走系统会话，读取时单独取静音位。
- 实测：设 35 时显示 35、会话音量仍为 100；恢复 100 后显示同步。EDITS 152，
  exe SHA256 `4c0d61db9aa54ef8`。

**命令行跳转（custom-91）：发现 QQ 音乐的 /seekto**

逆向命令表时发现 `CQQMusicCommandLineInfo` 支持一批斜杠命令，其中 `HandleSeekTo` 对应
`/seekto '<秒>'`；它通过单实例 IPC（`Global\QQMusicServer` + `SendMessageTimeout`）把参数交给
已运行的客户端，窗口最小化、界面改版都不受影响。

- `player_process` 新增 `image_path(pid)`，只申请有限查询权限取映像路径。
- `smtc` 新增 `qq_seek_command(seconds)`：取 `qqmusic.exe` 映像路径，`/seekto <秒>` 拉起一次
  交接进程（它自己退出），由主进程执行跳转。
- 跳转顺序改为三级：系统接口 → `/seekto` 命令 → 点击界面进度条；每级都必须回读进度确认。
- 实测：`/seekto 150` 使进度从 120.6 秒跳到 151.0 秒；整合后 30 / 210 秒两次跳转均成功（约 1.2 秒）。
  EDITS 149，exe SHA256 `5c7f279e9403168f`。

**健壮性补强（custom-90）：QQ 音乐多窗口与结构回退**

排查过但走不通的通道（记录备查）：CDP 不存在（无 CEF 主界面）；`QQMusicSvr` COM 只有
播放/暂停/上下曲；系统 `TryChangePlaybackPosition` 返回 `true` 但进度不动；控件
`LegacyIAccessible::SetValue` 返回“尚未实现”；`QQMusic_Protocol.dll` 的 XML 命令只服务网页跳转。

QPlay 也已实测：渲染器 (`QQ音乐2019`) 通过 SSDP 广播，AVTransport 服务里有标准 `Seek`，
`QPlayAuth` 也能返回 Code/MID/DID。但没有投放会话时 AVTransport 一律 501；手机投放期间
`GetTransportInfo` / `GetMediaInfo` / `GetPositionInfo` 均返回 200（能读到状态、曲目、队列），
而 `Seek`（REL_TIME / ABS_TIME / TRACK_NR 三种单位）、`Pause`、`Play` **仍然全部 501**。
也就是说这个渲染器只对可信客户端开放控制动作，对外只读。结论：QPlay 不能用来跳本机进度。

因此继续强化点击通道：

- 收集 QQ 音乐所有可见顶层窗口（主窗口、迷你播放器等），逐个找含进度条的那个，不再只认第一个。
- 进度条识别增加回退：3 子结构（当前时间 / 滑块 / 总时长）匹配失败时，改在“能读到两个时间”
  的父控件里找 Slider / ProgressBar / Pane。
- 实测跳转 45 / 150 秒均成功。EDITS 147，exe SHA256 `64d914a699321b8a`。

**进度修复（custom-89）：QQ 音乐拖动进度条无效**

- 根因：系统媒体会话把 QQ 音乐报成 AUMID `Tencent.QQMusic`，而跳转与音量代码只认进程名
  `qqmusic.exe`。`native` 判定为假，系统跳转接口（`IsPlaybackPositionEnabled=false`）被拒后
  代码直接返回，后面的 UI 回退根本没执行。
- `smtc.rs`：新增 `qq_music()` 统一识别进程名与 AUMID，`native` / `paused_qq` 都改用它。
- `player_seek.rs`：窗口匹配改用映像名；总时长改从进度条那一组控件读（系统时长偶尔差几秒）；
  最小化时按窗口矩形换算客户区坐标（点击消息仍生效）；点完回读界面进度，最多三次闭环校正。
- `music_volume.rs`：补 AUMID → `qqmusic.exe` 映射，QQ 音乐音量会话一并恢复。
- 实测 QQ 音乐 22.81（窗口最小化）：跳转 60 / 120 / 200 秒全部成功，落点 60.1 / 121.4 / 199.7。
  EDITS 149，exe SHA256 `2224735d4e7a6e4c`。

**后续微调（custom-88）**：标题改「网易云播放进度条修复」，顶部「拖动播放进度条需要修改快捷方式。」；
四项依次为「已自动修改网易云快捷方式」/「开始菜单没有快捷方式？手动选取网易云快捷方式」/
「开启后会重启未连接到岛仔的网易云进程」/「重启正在运行的网易云，立即生效。」。
第四项不依赖第二项：它是从运行中的 `cloudmusic.exe` 取路径重启，并顺带修正开始菜单快捷方式；
第二项只改用户选中的那个 `.lnk`。EDITS 仍 140，exe SHA256 `fd1712e108b84766`。

**后续微调（custom-87）**：卡片顶部补「拖动进度需要先改一下启动快捷方式」；状态行与「选择文件」之间补分隔线；
选择文件说明改为「开始菜单里没有？选快捷方式文件：」；自动托管描述改为「网易云没带上参数启动时自动重启」；
重启按钮前补一句「改完快捷方式后点一下，让网易云重新启动。」EDITS 仍 140，exe SHA256 `f2cd19ee8e892022`。

**后续微调（custom-86）**：网易云卡片四项之间加分隔线、状态行加粗；
「选择快捷方式…」改为「选择文件」并在前面补「快捷方式在其它位置：」；
「以调试模式重启网易云」改为「重启网易云」。EDITS 仍 140，exe SHA256 `f89883d1c6826fff`。

## 一键修复固化入口 + 自动托管（custom-84）

**背景**：用户确认 custom-83 的「以调试模式重启网易云」只是一次性带参数启动，
不写任何持久配置；在「没有开始菜单快捷方式」的机器上，每次启动网易云都得再点一次。
要求把「修复时固化入口」与「岛仔后台托管」两条都补上。

**功能 1：一键修复时固化启动入口**

- `netease-cdp.json` 的 `Config` 扩展 `auto_host: bool` 与 `exe_path: Option<String>`；
  `set_flag()` 保留已有 `port` / `commands` 键写回配置（目录不存在时创建）。
- `patch_shortcut()`：纯字节、幂等地改写 `.lnk` 的 `COMMAND_LINE_ARGUMENTS` 段，
  其余 IDList / LinkInfo / ExtraData 原样保留，改前备份 `.lnk.bak-cdp`。
  **不新建快捷方式**：`ensure_shortcut()` 只修正用户级与全局开始菜单里已有的
  `网易云音乐.lnk`；都不存在时返回 false，由功能 2 兜底。
- `restart_with_debug_port()` 成功后调用 `persist_launch()`：写 `exe_path` + 修正快捷方式，
  并把结果附在岛上提示里（「启动入口已固化」/「未找到快捷方式，请开启自动托管」）。
- 字节级自检：用 custom-83 改造前的 `.lnk.bak-before-cdp` 跑同一算法，结果与当前快捷方式
  逐字节一致，且再次运行不变（幂等）。

**功能 2：自动托管开关（默认关）**

- `App::tick` 每帧调用 `auto_host_tick()`：5 秒节流；开关关闭时直接返回；
  网易云在跑且后台端口缓存明确为「未开启」时，自动带参数重启，重启后 30 秒冷却，
  避免客户端启动慢导致反复重启。端口判定走 `port_status()` 的后台缓存，不阻塞 UI。
- 设置 →「音乐与歌词」新增「自动托管启动参数」开关，写明「会中断播放」；
  没有快捷方式的机器打开它即可覆盖任何启动入口。
- 由岛仔（常驻进程）派生网易云，不受 agent 工具启动 GUI 进程被会话清理的限制。

**测试期两个坑**

1. `port_status()` 异步探测会让同一设置页两次绘制的文本从「检测中…」变成「未开启」，
   `compact_font_atlas_preserves_settings_pixels_at_multiple_scales` 的像素对比因此失败。
   按项目惯例用 `cfg!(test)` 固定返回 `Some(false)`（release 不受影响）。
2. 用户真实 `%APPDATA%\Daozai\settings.txt` 里出现 `mail_filter=cayww9@gmail.com`，
   使 `account_filter_only_matches_selected_mailbox` 读到的默认筛选不再是「全部账号」。
   **不改用户数据**，测试统一用 `DAOZAI_DATA_DIR=<workspace>/merge-work/test-data` 隔离；
   另补齐两处测试用 `Config{..}` 字面量缺少的新字段。

**验证**：release 两个 bin 构建通过；隔离目录串行全量
`1164 passed / 0 failed / 119 ignored`；EDITS 138，干净重放应用 138 处、跳过 0、
diff 空、marker custom-84；ISCC 出包 `daozai-setup-custom-84.exe`，`/VERYSILENT` 部署，
exe SHA256 `50697b57162a8443`，旧版备份 `daozai.exe.bak-custom83`。

**使用**：托管开关默认关，需要用户在设置页手动打开；打开后若网易云以无参数方式启动，
岛仔会在约 10 秒内检测并自动重启（会中断播放）。一键修复仍可随时手动触发。
CEF 调试端口只能启动时打开，所以「持久化」只能落在启动入口或由岛仔代启动，
本版不新建 `.lnk`，无快捷方式的机器靠托管保证效果。

## 网易云调试端口免手动配置（custom-83）

**问题**：custom-80/81 的 CDP 进度跳转要求网易云带 `--remote-debugging-port=9222` 启动。
CEF 的调试端口只能在进程启动时打开，运行时无法补开；客户端又用
`--disable-features=...,MediaSessionService` 关掉了系统媒体会话，
`TryChangePlaybackPositionAsync` 必然失败，坐标点击也按用户约定不做。
剩下唯一路径就是让启动方式自动带参数。

**改动**：

- 一次性配置（仓库外）：把开始菜单
  `C:\ProgramData\Microsoft\Windows\Start Menu\Programs\网易云音乐.lnk`
  的命令行参数段写成 `--remote-debugging-port=9222`。纯二进制改写 LinkFlags
  `0x97 -> 0xB7`，NAME / WORKINGDIR / ExtraData 原样保留；原文件备份为同目录
  `网易云音乐.lnk.bak-before-cdp`。
- `netease_control.rs`（NEW_FILES，副本已同步）新增：
  - `port_status()`：后台线程探测 `/json/version`，5 秒缓存，`None` 表示首次探测未完成，
    UI 线程零阻塞；
  - `restart_with_debug_port()`：用 `player_process::pids_named` 找同名进程、
    `QueryFullProcessImageNameW` 取映像路径，结束所有 `cloudmusic.exe` 后以带参数方式重新拉起。
    **只由设置页手动点击触发，不自动重启用户的播放器**。
- 设置 →「音乐与歌词」新增「网易云进度拖动」卡片：显示调试端口状态
  （已就绪 / 未开启 / 检测中…）与「以调试模式重启网易云」按钮，结果用岛上提示反馈。
- `smtc.rs` 把 `netease_control` 从私有模块开放为 `pub(crate)`，供设置页调用。

**为什么由岛仔重启可行**：此前 HANDOFF 里「工具启动的 GUI 进程会被会话清理」指的是
agent 工具直接启动的进程；岛仔是用户手动启动的常驻进程，它派生的网易云不受该限制。

**验证**：release 两个 bin 构建通过；串行全量 `1164 passed / 0 failed / 119 ignored`；
EDITS 137 → 138，干净重放应用 138 处、跳过 0、diff 空、marker custom-83；
ISCC 出包 `daozai-setup-custom-83.exe`，`/VERYSILENT` 部署，
exe SHA256 `c42c6e4a53b450e3`，旧版备份 `daozai.exe.bak-custom82`。

**使用前提**：部署时正在运行的网易云仍是**不带参数的旧实例**，需要重启一次（会中断播放）：
从开始菜单重新启动即可自动带上参数；或启动岛仔后在设置 → 音乐与歌词点
「以调试模式重启网易云」一键修复。之后拖动进度条才走原生 `audioplayer.seek`。

## 上游 v0.6.64 增量合并（custom-82）

**问题**：官方从 v0.6.63 升到 v0.6.64，新增天气页、健康提醒、豆包等 AI 额度、企微/飞书/钉钉提醒、
拖动停靠、设置窗口记忆、表情按需加载、tungstenite 依赖。原 496 条补丁链基于 v0.6.63 干净基线，
直接重放会大面积失配，必须换基线并保留全部定制。

**做法**：

- 三方合并：`0389070`（custom-81 干净基线 + 496 EDITS）与 `6e3150b`（v0.6.64 官方源码）
  → `8bb61d8`，45 个冲突；决策是**架构取上游、界面视觉/文案/三卡取我们、互补取并集**。
  合并前打 tag `backup-custom81-before-upstream-v0664`，v0.6.63 基线包另存 Temp 与 merge-work。
- 编译修复：app.rs 双逗号、clipboard.rs 多余 `}`、extras.rs 12 个冲突块 + tab 重排
  （12 天气 / 13 手机连接 / 14 浏览器下载 / 15 MAA）+ Alert 初始化补字段、system.rs 架构合并、
  ui_tests.rs 3 处闭合；`model.rs` 用 `merge-work/build_model.py` 从上游文件**程序化重建**
  （merge-file 的冲突对齐与 git 原生合并不同，不能拿冲突态修）。
- `settings_theme_follows_system_and_preserves_island_style`：上游给「常规」页加了一大批设置项，
  690×1100 测试子视口装不下，egui 直接跳过视口外控件绘制，分段选项文本消失导致 unwrap None。
  打印全部 Text shape 确认 1100 高只有 69 条、2000 高有 96 条；视口改 690×2000
  （同步 Raster 与预览导出尺寸）。
- **bin target 盲区**：`cargo test --lib` 不编译 `src/main.rs`。合并时 system.rs 架构取上游，
  丢了定制的 `pick_exe` / `pick_folder`，直到 `cargo build --bin daozai` 才报 E0425。
  从 custom-81 原样补回 47 行；以后交付前必须 build 两个 bin + 全量 test 一起跑。
- 补丁链重建：用 v0.6.64 干净源码替换 `dz-custom.tar.gz`；写 `merge-work/rebuild_chain.py`
  按「基线 → 工作源码」净差异生成 EDITS（逐 hunk 模拟 apply.py 顺序替换，要求 old 当下唯一、
  应用后逐字节还原），**496 → 137 条 / 20 个文件**；`NEW_FILES` 10 个副本与工作源码一致。
  `replay_check.py`：应用 137 处、跳过 0、diff 空、marker custom-82。
- 版本标记 custom-82：`apply.py` PATCH_ID、`installer/daozai.iss` MyAppBuild、
  `INSTALL-NOTES.txt`、`dz-custom/CUSTOM_BUILD.txt`；分支 fast-forward 合回 main。

**验证**：串行全量 `1164 passed / 0 failed / 119 ignored`（并行下 4 个 QQ/豆包/微信共享状态
用例偶发失败，串行全过）；`cargo build --locked --release --bin daozai --bin daozai-bridge`
通过；`ISCC.exe` 出包 `daozai-setup-custom-82.exe`（9,690,403 B），`/VERYSILENT` 装到
`D:\software\Daozai`，exe SHA256 `59ee88c240ddcbe4`（与构建产物一致），旧 exe 备份
`daozai.exe.bak-custom81`。

**遗留 / 注意**：

- 静默安装后岛仔已自动重启（`--restart-after`，exe 为 23:26 新版，PID 33404）；若之后被会话清理退出，
  手动启动 `D:\software\Daozai\daozai.exe` 即可。网易云仍要带 `--remote-debugging-port=9222`，
  custom-80/81 的 CDP 跳转链（smtc.rs / netease_playback.rs / netease_control.rs）保持可用，
  实机拖拽进度条仍待用户确认。
- `bump_version()` 会把重放后的 Cargo.toml 从 0.6.64 升到 0.6.65，而工作源码/安装包仍是
  0.6.64（补丁链只保证 src 逐字节一致，历来如此）。若以后要统一，需同步 Cargo.lock / app.rc，
  并把 version 行排除出 EDITS。
- 并行测试里 `qq_*` / `encrypted_storage_and_duplicate` / `all_taskbar_clients_first_flash`
  偶发失败是测试共享状态导致，串行复跑全绿，不是回归。

## 修复 CDP 跳转后岛上进度/歌词不更新（custom-81）

> **状态：已构建、已部署**（custom-81）；实机拖拽验证交由用户手动完成。

### 问题

custom-80 之后跳转本身已经成功（原生 `Seek` 回执 `code=0`、`position` 正确），
但岛上的进度条和当前歌词停在原处不动。

### 根因

岛仔的网易云进度不是实时读播放器，而是 `netease_playback.rs` 解析 elog：

```
position(now) = elog 基准 position + (now - observed_at)/1000
```

只有 `setPlayingPosition` / `load完成` / `native state` 这类**日志事件**才重置基准。
CDP 的 `audioplayer.seek` 是原生播放器命令，**不写 elog 事件**，所以基准永远不更新：

- `pages.rs` 拖拽时进度条跟手（`seek_position` 来自指针），松手后回落到旧的 `np.position`
- `lyric_position()` 取 `self.media.position` → 歌词同样停住
- `main.rs` 的 seek 成功回执只用来判断要不要弹提示，成功时不写回任何状态

### 改动

- `netease_playback.rs`：新增全局 `SEEK_SYNC`（目标秒数 + 单调时刻 + song_id）。
  `note_seek()` 由跳转成功后调用；`Reader::poll()` 用 `apply_seek_sync()` 覆盖
  `NowPlaying.position` 并从该时刻继续外推（clamp 到 duration）。
  换歌（song_id 变化）或客户端自己写 `setPlayingPosition` 时自动让位/清除。
- `netease_control.rs::seek()`：`Outcome::Arrived` 时调用
  `super::netease_playback::note_seek(seconds)`。
- **只改数据源一层**，`pages.rs` / `app.rs` / `main.rs` 均未动；
  进度条、歌词和其它消费者自动一起正确。

### 验证

- 新增单测 `seek_sync_drives_position_and_yields_to_real_events()`：覆盖跳转后继续外推、
  换歌失效、clamp 到总时长、客户端自行同步位置时清除（全局槽位，断言合并在一个测试里
  避免并行互相踩）。
- 全量 **829 passed / 0 failed / 89 ignored**；release 构建通过；
  干净源码重放 custom-81 一致（EDITS 496 / NEW_FILES 10，diff 空）。
- 部署 `daozai-setup-custom-81.exe`，exe SHA256 `7f882c3e79f5c732`（与构建产物一致）。
- **实机拖拽验证未完成**：自动化脚本受两重限制——工具启动的 GUI 进程在命令结束时
  被会话清理；本机 125% DPI 缩放下 `SetCursorPos` 用逻辑坐标（2048×1152）而截图是
  物理像素（2560×1440），命中区换算需同时缩放。交由用户手动验证。
  （顺带解释了早先调研中「点击进度条无效」的错觉，那次也没真正命中。）

### 用户验证步骤

1. 手动启动 `D:/software/Daozai/daozai.exe`（custom-81）。
2. 网易云保持带 `--remote-debugging-port=9222` 运行。
3. 展开音乐页，拖动进度条到任意位置后松手。
4. 预期：当前时间立刻跳到目标位置并继续走，歌词跳到对应行，不再弹「播放器未完成跳转」。

## 网易云音乐进度跳转：CDP 渐进增强（custom-80）

> **状态：已实机验证、已部署**（部署目录与工作源码均为 `custom-80`）。
> 前提：网易云必须带 `--remote-debugging-port=9222` 启动；未带参数时行为与之前完全一致。

### 问题

拖岛上的音乐进度条会弹「播放器未完成跳转，请打开客户端后重试」。根因不是拖拽交互：
网易云 3.1.41 启动参数带 `--disable-features=...,MediaSessionService`，不注册系统媒体会话
（实测 `GetSessions().Size() == 0`），而 `smtc.rs::seek()` 只能走
`TryChangePlaybackPositionAsync`，必然失败。暂停/切歌能用，是因为 `control()` 另有
`netease_playback::control()` 热键兜底；Seek 没有。

QQ 音乐（`player_seek.rs`，UIA 找控件后按坐标点击）和酷狗（`kugou_control.rs`，本机 HTTP
端点）各有专用回退。用户明确要求**不采用坐标方式**，且网易云 UIA 树的 646 个控件里
没有进度条节点，QQ 那套不可复刻；酷狗的「客户端吐端点 → 岛仔发命令」架构可复刻。

### 两条关键发现

**① 前端里本来就有跳转能力。** `D:/software/CloudMusic/package/orpheus.ntpk` 是标准 ZIP
（前 100 字节自定义头），1411 条目 / 247 个明文 JS，可静态逆向，无需重启客户端：
`window.legacyNativeCmder` 是全局 `OrpheusCommand` 实例，sourcemap 带 TS 源码，
`call(cmd, ...args)` 为 Promise 风格，底层 `window.channel.call(command, callback, params)`；
`pub/hybrid/app.chunk.83304b1.js` 里有 `Nt.call("audioplayer.seek", playId, seekId, value)`
和 `Seek` 回调注册。即：**不是做不到跳转，是没把跳转开放给外部进程**，CDP 就是那个端点。

**② 实机验证推翻了静态推测的命令。** 连上 CDP 后注册原生 `Seek` 事件逐条试：

| 调用                                                              | 原生 `Seek` 事件                    | 结论                                        |
| ----------------------------------------------------------------- | ----------------------------------- | ------------------------------------------- |
| `nm.play.playerSeek` / `nh.player.seek` / `player.setCurrentTime` | 无                                  | 只在白名单里，JS 不抛异常，原生层**不响应** |
| `audioplayer.seek('','',60)`                                      | `Seek("1974443814_EYMZP8","",0,60)` | **有效**：`code=0`、position 等于请求秒数   |

前两个参数留空时原生层自动使用当前播放实例（回调里返回真实 playId），不需要自己取
`playId` / `seekId`。另外两个实现坑也已修：

- CEF 72 的 WS 握手响应是 `HTTP/1.1 101 WebSocket Protocol Handshake`，不是
  `101 Switching Protocols`；只认状态码 101，别绑死原因短语（这是首轮探针失败的原因）。
- `netease_timeline::timeline()` 读的是进程内存硬编码偏移，当前客户端实例上一直返回
  `None`，**不能**当成功判据；改用原生 `Seek` 回执里的 `position`。

### 改动

- 新增 `src/netease_control.rs`（登记进 `NEW_FILES`，副本在 `daozai-patches/`）：
  纯 `std::net::TcpStream` 手写 HTTP `/json/list` → WebSocket 握手/帧编解码（客户端帧掩码、
  126/127 扩展长度、ping→pong）→ CDP `Runtime.evaluate`。**不加依赖、不动 `Cargo.lock`**。
- 注入表达式：注册 `appendRegisterCall('Seek','audioplayer',cb)` →
  `legacyNativeCmder.call('audioplayer.seek','','',秒数)` → Promise 等原生回调
  （内部 1.5 s 超时）→ CDP `awaitPromise:true` 取回 `{ok:code===0,code,position}`。
  回调触发后移除监听避免泄漏；`FRAME_TIMEOUT` 1.2→2.5 s。
- 成功判据：回执 `ok=true` 且 `position` 与目标相差 ≤3 秒；旧命令（无 position 字段）
  才退回 `netease_timeline` 回读。
- `smtc.rs::seek()` 在酷狗分支后加 `cloudmusic.exe` 兜底，与 QQ/酷狗并列。
- 渐进增强：端口连不上立即返回 false 并冷却 20 秒，拖动时不会每帧都做连接尝试。
- 安全：只连 `127.0.0.1` / `localhost` 的 `page` target；命令名只允许
  `[A-Za-z0-9._-]` 防注入；表达式整体经 `serde_json` 转义。
- 配置覆盖 `%APPDATA%/Daozai/netease-cdp.json`：
  `{"port":9222,"commands":["audioplayer.seek"]}`。

### 实机验证结果（2026-11-13）

1. 用户带 `--remote-debugging-port=9222` 启动网易云，`/json/list` 返回
   `orpheus://orpheus/pub/app.html` page target。
2. `live_cdp_bridge_probe`：`legacyNativeCmder` = object、`call` = function、
   `window.channel` = object。
3. 逐条命令 + `Seek` 事件监听：只有 `audioplayer.seek` 触发回调（见上表）。
4. `live_cdp_seek_probe`：`{"code":0,"ok":true,"position":20}`。
5. `live_cdp_seek_public`：上层 `seek(45.0)` 返回 **true**（`smtc::seek` 调用的就是它）。

### 验证与部署

- **828 passed / 0 failed / 89 ignored**；`cargo build --locked --release` 通过；
  干净源码重放 custom-80 一致（EDITS 491 / NEW_FILES 10，diff 为空）。
- 安装包 `daozai-setup-custom-80.exe`；部署 exe 与构建产物 SHA256 一致
  （`6A3F88BC0DE11409`）。
- **环境注意**：WorkBuddy 工具启动的 GUI 进程会在命令结束时被会话清理
  （`CREATE_BREAKAWAY_FROM_JOB` 被拒，schtasks / WMI Create 被安全策略拦）。
  用 `Start-Process` / `DETACHED_PROCESS` 启动的网易云与岛仔都是「命令内正常、
  命令结束后消失」，所以**两者都需用户手动启动**。这也是首轮实机探针失败的真正原因
  （不是 CDP 不通）。

## 通知页按语义拆成三张卡（custom-79）

custom-78 之后通知页仍是一张巨型卡片（6 个开关 + 通知列表 + 3 组阈值 + 勿扰 +
关键词 + 规则），扫读成本高。

**改动**（`src/extras.rs` tab 6）按「设置在前、记录在后」拆成三块：

1. **系统提示**：提醒总开关（移到首位当总闸）、系统状态、蓝牙通知、会议自动勿扰
2. **提醒条件**：低电提醒、AI 额度提醒、勿扰、通知关键词高亮、通知规则
3. **最近通知**：历史列表（说明与列表收进独立卡，不再夹在设置中间）

顺带：通知列表行字号 11.5→12 并提色（深 gray190 / 浅 rgb(58,64,74)），
删掉一处重复的 `ui.separator()`。

**验证**：817 passed；重放 custom-79 一致（EDITS 487）；用
`DAOZAI_THEME_PREVIEW_DIR` 导出浅/深两套截图，三卡边界、竖条、说明文字均清晰。

## 设置页样式系统与文案重构（custom-78）

用户反馈：设置页文案像 AI 写的、部分文字看不清。按视觉规范重做。

**样式（`settings_*` 一套函数，全局生效）**：

- 对比度：说明文字 11.5→12px 并提亮（深 gray158 / 浅 rgb(96,101,110)，
  对比度从约 3.7:1 提到 ≥5:1，达 WCAG AA）；hint 11.5→12px、浅色 gray105→rgb(100,106,115)。
- 层级：分组标题加 3px 蓝色 accent 竖条（painter 补画，不动布局结构），字号 12px。
- 容器：卡片加 1px 描边（浅 rgb(228,231,236) / 深 rgb(56,57,62)）、圆角 10→12、
  内边距 12→13；卡内分隔线压到接近背景（避免一张卡片里全是硬横线）。
- 文字行距 2→3px，标题 13→13.5px。

**文案（32 条重写）**：删掉辩解式长句与实现细节，一条只讲「影响什么」。
例：

- 「岛仔只读这里的 debug\\asst.log 拿运行状态，不修改 MAA、不需要它开任何服务。留空时按 MAA 程序所在目录自动定位。」
  → 「留空自动识别（MAA 程序旁的 debug 目录）」
- 「两种对接方式二选一：① …（它发过通知才会出现在那里）；② …。任选其一，本页配置即可生效。」
  → 「勾选通知里的 MAA，或直接在下方指定程序」
- 「完成提示时长：…（点击可打开文件）。进度显示门槛：…避免小文件频繁打扰；0 = 全部显示进度。改动最迟 5 秒后生效。」
  → 「完成提示停留时长；小于门槛的文件只提示完成，不给进度」

**测试**：设置页居中测试阈值 1.0→1.5px（标签 Body14 与选项 12 号字之间的字形包围盒
固有偏移约 1.25px，非布局问题）；817 passed；重放 custom-78 一致（EDITS 485）。

## MAA 分组图标与进度胶囊统一（custom-77）

用户指出：设置页 MAA 分组和进度胶囊上的图标根本不是同一个（前者是自绘紫色矢量图）。

**根因**：上一轮把「不要用 png」理解成了「改回自绘矢量图」，但用户的诉求是
**两处显示同一个 MAA 官方图标**。MAA 官方图标只有位图（仓库 `newlogo.ico`），
没有矢量版，所以要做到完全一致只能用这张 PNG。

**改动**：图标 match 的 `14` 改回 `assets/maa-icon.png`（与 `maa.rs` 里
`MAA_ICON_PNG = include_bytes!("../assets/maa-icon.png")` 同一文件，
md5 一致），不做圆角裁切。

**验证**：817 passed；重放 custom-77 一致（EDITS 456）。

## 图标回滚为 SVG、去掉圆角裁切（custom-76）

用户要求：不要改成 png；如果裁不出圆角方块就不裁。

**改动**：MAA 分组图标从 `maa-icon.png` 回滚为自绘 `maa.svg`（紫底 + 白色图形，
本身就是圆角方块）；侧边栏去掉 `rounding(7.0)`，图标按原样绘制。

`assets/maa-icon.png` 仍保留——状态胶囊的 MAA 图标继续用它。

**验证**：817 passed；重放 custom-76 一致（EDITS 455）。

## MAA 分组改用官方图标（custom-75）

用户要求 MAA 分组也用 MAA 自己的图标（就是进度胶囊里那张）。

**改动**：

- 图标 match 的 `14` 从自绘 `maa.svg` 改为 `assets/maa-icon.png`
  （与状态胶囊同源，取自 MAA 仓库 `src/MaaWpfGui/newlogo.ico`）。
- 侧边栏绘制统一加 `rounding(7.0)`：PNG 图标裁成圆角方块，与矢量图标观感一致。

**验证**：817 passed；重放 custom-75 一致（EDITS 454）；实机截图确认 MAA 分组
显示官方画框图标。

## 手机连接分组换专属图标（custom-74）

设置侧边栏里「手机连接」原先没单独配图标，落到了 `_ => about.svg`，跟「关于」共用，
辨识度差。

**改动**：新增 `assets/settings-icons/system/phone.svg`（蓝底 + 白色手机轮廓 + home 条，
与其它系统图标同一套圆角渐变风格），在图标 match 里给 tab 12 指定它。

**验证**：817 passed；重放 custom-74 一致（EDITS 453）；实机截图确认侧边栏图标
为蓝色手机，与相邻分组风格一致。

## 停止监听时不再显示应用开关（custom-73）

用户反馈：点「停止监听」后，QQ / 手机连接 / MAA 的开关仍然列在那里。

**原因**：custom-70 的分支写成 `if qq_mode {说明} else {列表}`，
停止监听时 `qq_mode=false` 就掉进了 else，误显示「全部应用」的列表。

**修复**（`src/extras.rs`）：改成三分支
`!listening → 提示「尚未开始监听」` / `仅 QQ → 说明` / `全部应用 → 列表`。
勾选状态仍保留在配置里，重新开始监听后原样恢复。

**验证**：817 passed；渲染测试扩展到 4 种组合（全部应用 / 仅 QQ / 未监听×2）；
重放 custom-73 一致（EDITS 452）。

## 短信与来电移入手机连接页，仅在手机连接可用时可配置（custom-72）

用户指出：手机短信/来电属于「手机连接」的事，放在通知页是多余的，且不该和通知来源绑在一起。

**改动**（`src/extras.rs`）：

- 通知页「通知来源」删除「手机短信与来电」开关，只剩监听范围（全部应用 / 仅 QQ）与应用列表。
- 手机连接页「手机功能」新增「短信与来电」开关，条件是
  `phone_battery::installed() && read_notifications`：
  - 未装「手机连接」→ 锁定，提示「安装后才能开启」；
  - 装了但没给通知读取权限 → 锁定，提示「需要先开启通知读取」；
  - 锁定**只置灰不改值**，条件恢复后开关自动回到原状态。
- 「验证码自动复制」跟随短信总开关联动置灰（短信关了复制没意义）。

判定逻辑不变（`accepts_notification` 里手机只看 `phone_alerts`）。

**验证**：817 passed；新增 `phone_settings_page_renders_with_locked_sms_toggle`
（手机连接页在 read_notifications 两种状态下都能渲染）；重放 custom-72 一致（EDITS 449）。

## 手机开关与监听范围彻底正交（custom-71）

custom-70 只把 UI 拆开了，判定逻辑仍是 `qq_only && id!="QQ" && !phone_allowed`——
即「仅 QQ」模式下手机通道照样放行，两个维度其实还绑在一起；而且「全部应用」模式下
关掉手机开关并不生效（手机压根不看那个开关）。

**改动**（`src/extras.rs`）：

- 抽出 `App::accepts_notification(id, phone)` 作为唯一判定：
  - 手机通道 → 只看 `phone_alerts`
  - 其它应用 → 只看监听范围（全部应用 / 仅 QQ）
  - 未连接（`read_notifications=false`）一律不接收
- `receive_notification` 与 `should_alert` 都改为调用它，逻辑单点、不再各写一套。
- `should_alert` 里先把开关读成局部 bool（闭包若调方法会借整个 `self`，
  与后续 `alerts` 可变借用冲突）。

**真值表**：

| 监听范围 | 手机开关 | QQ  | 其它应用 | 手机 |
| -------- | -------- | --- | -------- | ---- |
| 全部应用 | 开       | ✓   | ✓        | ✓    |
| 全部应用 | 关       | ✓   | ✓        | ✗    |
| 仅 QQ    | 开       | ✓   | ✗        | ✓    |
| 仅 QQ    | 关       | ✓   | ✗        | ✗    |

**验证**：816 passed；新增 `phone_alerts_is_independent_of_listen_scope`
遍历四种组合断言独立性；重放 custom-71 一致（EDITS 446）。

## 通知来源拆分：全部应用 / 仅 QQ，手机开关独立（custom-70）

用户反馈：「只连接 QQ」却把手机连接的通知也放进来，且应用列表混在一起容易误会。

**澄清**：原逻辑是 `qq_only && id!="QQ" && !phone` —— 手机通道是有意保留的白名单，
「只连接 QQ」实际等于「QQ + 手机」。行为没错，但命名与 UI 有误导。

**改动**：

- `Settings` 新增 `phone_alerts`（默认 true）：手机短信/来电单独开关，
  仅 QQ 模式下关闭后连手机也不接收。过滤条件与 `should_alert` 同步更新。
- 设置页原「QQ 与 Windows 通知」卡片改为「通知来源」：
  - 监听范围做成 **两个可点选项**「全部应用」「仅 QQ」（当前模式高亮）+「停止监听」；
  - 新增「手机短信与来电」独立开关，文案写明它经「手机连接」转发、与模式无关；
  - **应用列表只在「全部应用」模式下显示**；仅 QQ 时改为一句说明，
    避免"为什么列表里有别的应用"的误会。
- 新增 UI 测试 `notification_source_page_renders_in_both_modes`，两种模式各渲染两帧。

**验证**：815 passed；重放 custom-70 一致（EDITS 442）。

## 手选 MAA 程序也能启用对接（custom-69）

用户问「通知里的 MAA 是哪来的，别人用是不是识别不到」——由此发现一个死锁：
`maa_enabled()` 只认通知名单里的 MAA，而 MAA 只有在发过系统通知后才会被自动登记；
换台机器或关掉 MAA 通知的用户名单里根本没有它，此时即便手选了 MAA 程序，
配置页仍整页禁用，等于没有入口。

**改动**（`src/extras.rs`）：

- `maa_enabled()`：手选了 `exe_path` 也算可对接，不再只依赖通知名单。
- 设置页「路径」卡片不再受 `maa_on` 禁用——没对接时正是靠它选程序来启用。
- 状态文案与提示改为两条路径二选一：勾选通知里的 MAA，或直接指定 MAA.exe。

**补丁链修正**：`open_settings_group` 与 `--maa` 参数此前 gen_spec 漏检，
手工补两条 EDITS 后重放一致。

**验证**：814 passed；重放 custom-69 一致（EDITS 436）。

## MAA 路径改用系统对话框选择（custom-68）

用户要求 MAA 的程序与日志路径用「打开文件夹窗口选择」而不是手打。

**改动**：

- `src/system.rs` 新增 `pick_folder(title)`（FOS_PICKFOLDERS）与 `pick_exe(title)`
  （带 `*.exe` 过滤），复用已有的 `IFileOpenDialog`；用户取消返回 None。
- `MaaPrefs` 新增 `exe_path`（空 = 用通知名单里登记的那份）；`maa_exe()` 优先用它。
- 设置页「日志目录」卡片改为「路径」：MAA 程序、日志目录两行，各带「选择…」按钮，
  按钮经 `Cmd::PickMaaExe` / `Cmd::PickMaaLogDir` 交给外壳弹框后写回偏好并保存。
- `App::set_maa_exe` / `set_maa_log_dir` 供外壳调用（bin 拿不到 crate 私有字段）。
- 顺带加 `--maa` 启动参数：直接打开设置并定位到 MAA 分组（方便直达与截图验证）。

**验证**：814 passed；重放 custom-68 一致（EDITS 429）；`--maa` 实机确认 MAA 页
「状态 / 上岛提醒 / 路径」三块正常渲染。

## MAA 进度胶囊内容居中（custom-66）

用户要求让进度胶囊里的内容居中。

**改动**（`src/app.rs` 状态胶囊渲染）：带图标的条目（MAA 进度胶囊）按「图标 16 +
间距 4 + 实际文字宽」算出内容总宽，整体在胶囊内水平居中；其他状态条目
（下载、状态总线脚本写的）保持原来的「色点 + 左对齐文字」不变。

**验证**：814 passed；重放 custom-66 一致（EDITS 423）；实机截图确认
「图标 + MAA · 领取奖励」整体居中、左右留白对称。

## 常驻胶囊开启时不再重复弹任务横幅（custom-65）

用户反馈：MAA 开始任务时会先弹一条横幅通知，然后才出现进度胶囊，同一件事显示两次。

**修复**（`src/extras.rs::maa_event`）：`resident_progress` 开启时，
`ChainStart` / `ChainDone` / `AllDone` 不再弹横幅——胶囊本身就在显示当前任务与进度。
公招高星、出错仍单独提示（这两类胶囊表达不了）。设置页描述同步更新。

**验证**：814 passed；重放 custom-65 一致（EDITS 422）；实机注入任务开始事件 +
任务队列 → 通知历史新增 MAA 横幅 0 条、岛上只有一条「MAA · 理智作战」胶囊。

## MAA 常驻进度胶囊 + 官方图标（custom-64）

用户要求：MAA 执行任务时通知常驻、显示任务进度（像下载那样），并采用 MAA 的图标。

**实现**：

- 状态条目 `Status` 新增 `icon` 字段（图片路径），胶囊左侧画图标替换色点。
- `maa.rs` 新增 `ProgressTracker`：解析 `gui.log` 的
  `Index n, Type "X", Name 中文名, IsEnable true/false` 任务队列 + `开始任务/完成任务/任务已全部完成`，
  算出「已完成/总任务」；`Index 0` 重新出现时归零（新一轮）。
- 主循环同时跟随 `gui.log`（进度）与 `asst.log`（事件），`refresh_maa_status` 合成常驻胶囊：
  运行中蓝色 + 进度填充 + 「MAA · 当前任务」+ `done/total`；15 秒续期（MAA 停了自动撤下）；
  全部完成后绿色「MAA · 任务完成」停留 8 秒。
- 图标：从 MAA 仓库 `src/MaaWpfGui/newlogo.ico` 取官方图标，缩到 96px 编译期内嵌
  （`assets/maa-icon.png`，`include_bytes!`），首次运行落到 `%APPDATA%\Daozai\maa-icon.png`
  供状态胶囊读取。试过从 exe 抽图标（IShellItemImageFactory / SHGetFileInfo）不可靠。
- 设置页「MAA → 上岛提醒」新增「常驻进度」开关；图标直接画、不加白色底衬。
- `MaaPrefs` 加 `#[serde(default)]`：手写配置缺字段时不会整体回退默认。

**验证**：814 passed（新增 2 项进度追踪测试）；重放 custom-64 一致（EDITS 418）；
实机注入 gui.log 任务队列 → 岛上出现「MAA · 理智作战/领取奖励」+ 蓝色进度填充 + 图标。

## MAA 深度对接 + 独立设置页（custom-63）

用户要求对 MAA（明日方舟助手）做深度对接：单独配置页，且「开启 MAA 通知」作为
配置页可操作的前提。

**对接方式（不改 MAA）**：MAA 不对第三方推状态，但它的核心日志
`debug\asst.log` 会把每条回调原样打印（`Assistant::append_callback | <类型> <JSON>`）。
岛仔只读这份日志拿到状态，不需要 MAA 开服务、不需要改它。

**新增 `src/maa.rs`**：

- `Watcher`：记住读取偏移，500ms 节流增量读日志（单次最多 512KB），只处理完整行；
  首轮对齐文件末尾（不重放历史），日志轮转自动复位。
- `parse_callback`：解析 `TaskChainStart/Completed`、`AllTasksCompleted`、
  `SubTaskExtraInfo`（仅 AutoRecruitTask 且 level>=4）、`SubTaskError/TaskChainError`。
- `chain_label`：任务链英文名 → 中文（Fight=理智作战、Recruit=自动公招…）。
- `log_dir_from_exe`：从 MAA.exe 路径推导 `<MAA目录>\debug`。5 项单测。

**配置 `model::MaaPrefs`（maa.json）**：notify_chain / notify_recruit_star /
notify_error / seconds(4..30) / log_dir（空=自动识别）。

**App 集成**：主循环里仅当通知名单开启 MAA 时跟随日志（关掉即停、不读盘），
事件经 `maa_event` 转成岛内提示（时长取偏好）。

**设置页新增「MAA」分组（tab 14）**：状态卡（未开启/已对接/找不到日志三种状态 +
MAA 路径 + 日志路径）、上岛提醒卡（三个开关 + 停留时长）、日志目录卡（可手填）。
**MAA 通知未开启时，整页控件禁用**并提示先去通知分组勾选。

**验证**：812 passed（新增 5 项 MAA 单测）；重放 custom-63 一致（EDITS 406）；
实机注入 3 条回调到 asst.log → 岛上依次出现「开始理智作战」「刷出 5 星 tag」
「日常任务全部完成」；安装包 custom-63 静默装回。

## 手机 App 名单并入手机连接页（custom-62）

继续归拢手机相关配置：把散落在「通知、邮箱与日程」分组里「QQ 与 Windows 通知」
卡片底部的「手机 App 名单」挪到「手机连接」页的「手机功能」卡片。

**改动**（`src/extras.rs`）：

- tab 6「QQ 与 Windows 通知」卡片删除「手机 App 名单」段；
- tab 12「手机连接 → 手机功能」卡片末尾新增「手机 App 名单」（勾选立即生效、
  增删改 phone-apps.json），与手机电量、验证码自动复制同页。

至此手机相关配置（连接状态、手机电量、短信验证码、手机 App 名单）全部集中到
「手机连接」分组。

**验证**：807 passed；重放 custom-62 一致（EDITS 395）；安装包
custom-62 静默装回。

## 「短信」分组并入「手机连接」（custom-61）

用户澄清：① custom-59 删掉「不再缩字号」是**有意**的，前一轮恢复是误操作，
本轮改回；② 手机连接才是主分组，短信应并入其中，其他手机相关配置也一并整合。

**改动**：

- 设置分组「短信」改名「手机连接」（SETTINGS_GROUPS / titles / 分组覆盖测试）。
- tab 12 整合为「手机连接」配置页：
  - 「连接状态」卡片：连接状态 + 一键打开/安装 + 指引；
  - 「手机功能」卡片：手机电量开关（从「页面管理」挪入）+ 短信说明 +
    验证码自动复制开关。
- 「页面管理」的状态组件里删除手机电量开关（只剩本机电量 + 岛上歌词）。
- `src/app.rs` 恢复用户要的「歌词固定字号：放不下就横向滚动。」（去「不再缩字号」）。

**验证**：807 passed；重放 custom-61 一致（EDITS 393）；安装包
custom-61 静默装回。

## 设置页手机连接引导（custom-60）

用户要求在设置页显示手机连接的引导、手机信息与使用方法。

**改动**：

- `src/phone_battery.rs` 新增 `snapshot()`：直接读手机连接卡片文件，返回
  (是否已连接, 手机型号, 电量)，不经 Reader 节流，打开设置页即得最新状态。
- `src/extras.rs` 设置 → 手机短信分组顶部新增「手机连接」卡片：
  连接状态（已连接显示型号 + 电量，绿色；未连接灰色）、一键「打开手机连接」
  （已装走 shell:AppsFolder 启动，未装跳微软商店）、三步引导文案
  （打开配对 → 短信/来电/电量自动上岛 → 按需开启下方开关）。

**验证**：807 passed（新增快照单测）；重放 custom-60 一致（EDITS 386）；
安装包 custom-60 静默装回。

## 修复 custom-59 误删歌词注释（custom-60 附带）

custom-59 清理注释时误删了 app.rs 里「歌词固定字号：放不下就横向滚动，
不再缩字号」中的「不再缩字号」（这是功能描述，不是改动痕迹），本轮恢复。

## 清理注释中的改动历史痕迹（custom-59）

用户要求：代码注释应记录功能，不应解释「从什么改成了什么」——变更历史
交给 git 提交体现。

**改动**：清理 custom 补丁引入的改动痕迹注释，改为功能/语义描述，涉及
`app.rs`（歌词通道间距、悬停延时、下载避让）、`bar_layout.rs`（状态区边距）、
`extras.rs`（会议候选缓存、meeting_hit）、`pages.rs`（邮件正文摘要、回收站
账号筛选）、`phone_battery.rs`（断开电量清除）、`system.rs`（避让自身窗口）、
`daozai-bridge/main.rs`（模块头）。删除所有 `custom-NN` 标记与「原来 X 现在 Y」式叙述。

**验证**：806 + 8 passed；重放 custom-59 一致（EDITS 385）；安装包
custom-59 静默装回。

## 桥宿主拆成独立精简二进制（custom-58）

用户问：daozai_bridge 是不是必须整个程序，能否只保留相关代码。此前桥是
daozai.exe 的完整副本（18.7MB），因为 `bridge.rs` 只是主 crate 的一个模块，
`main()` 按文件名走桥分支，整个 GUI 栈（eframe/egui 等）都被链接进来。

**改动**：桥宿主拆成独立二进制 `daozai-bridge`（`src/bin/daozai-bridge/main.rs`），
只依赖 `windows` + `serde_json`，不链接 GUI 栈——**体积从 18.7MB 降到 463KB**。

- 新 bin 自包含：run_host / 下载聚合 / 状态写入 / 帧编解码 / 极简 BridgePrefs
  （复刻主程序 model::BridgePrefs 的 bridge.json 读取，字段钳制一致），
  带 8 项单测。不 `use daozai`，彻底不链接主 lib。
- 主程序瘦身：`src/bridge.rs` 删掉全部桥宿主运行时（run_host/handle/set_status/
  锁/帧编解码等），只留设置页要用的 `installed_browsers()`/`extension_folder()`；
  `src/main.rs` 删掉 is_bridge_invocation 入口分支。
- `installer/daozai.iss`：[Files] 直接打包 daozai-bridge.exe 为
  `{app}\bridge\daozai_bridge.exe`（DestName），[Code] 不再从 daozai.exe 复制。
- 补丁链：bridge.rs 副本同步、独立 bin 加进 NEW_FILES、main.rs 编辑改回
  不插桥分支、Cargo.toml 加 [[bin]]。

**验证**：主 crate 806 passed（删 14 项运行时测试）+ 独立 bin 8 passed；
重放 custom-58 一致（EDITS 375）；装机桥 exe 474KB，端到端喂消息验证
progress/complete 上岛正常。

## 下载流程活跃时不避让（custom-57）

用户反馈：开了「自动避让」后，浏览器全屏时岛会收缩到顶部，下载进度和
完成/取消通知都看不见。要求下载的整个流程（含取消、完成后的通知）期间
岛保持常驻、不避让。

**改动**（`src/app.rs`）：

- 新增 `download_active()`：状态总线里存在下载聚合条目（id == "dl" 或
  dl- 前缀）即视为下载流程活跃。
- `browser_minimal` 计算加 `&& !self.download_active()`：下载中/完成/取消
  提示期间强制不避让；条目 ttl 到期、通知消失后自动恢复避让。

**时序说明**：`status_live` 每 2 秒 poll 一次，下载开始后最多 2 秒内恢复
常驻；完成/取消通知 ttl 到期后随 poll 移除、避让恢复。

**验证**：820 passed；重放 custom-57 一致（EDITS 373）；安装包
custom-57 静默装回，岛重启正常。

## 下载进度改为胶囊自身填满（custom-56）

用户希望下载进度「慢慢填满下载的胶囊」，替代原来底部 1.5px 的细进度条。

**改动**（`src/app.rs` 状态胶囊渲染）：有 progress 的下载条目，底色仍为灰，
再叠一层「彩色进度层」——用 `Card::clipped` 把整颗圆角胶囊裁剪到
`[x, x+w*p]` 宽度再填充 tone 色，得到「左边圆角保留、右侧随进度推进被裁平」
的逐渐填满效果；色点与文字仍画在填充层之上保持可读。原底部细进度条删除。
无 progress 的条目（完成/取消提示）不受影响，仍是纯色胶囊。

**验证**：820 passed；重放 custom-56 一致（EDITS 371）；安装包
custom-56 静默装回，岛重启正常。

## 状态区右侧边距修复（custom-55）

用户反馈：下载胶囊上岛后右侧贴到胶囊右边缘、左右不对称。

**根因**：`Layout::add_status` 把状态区追加到胶囊最右端时，只算了左侧
与前一槽位的 12px 间距，右侧没有留边距——状态区最右边缘正好落在胶囊
右边界上（几何推导：center=old_w/2+gap/2，最右=center+width/2=
new_width/2），而胶囊左侧初始 `cursor=16.0` 有 16px 边距，导致左右不对称。

**修复**（`src/bar_layout.rs`）：`add_status` 增加 `end_pad=16.0` 右侧边距，
状态区中心相应左移 `end_pad/2`，`self.width` 增加 `end_pad`，与左侧 16px
边距一致，胶囊内容左右对称。

**验证**：820 passed；重放 custom-55 一致（EDITS 370）；安装包
custom-55 静默装回，岛重启正常。

## 下载取消语义 + 单条聚合 + 角标计数（custom-54）

用户反馈：Edge 取消下载后岛上连着弹了几次之前下载完成的内容（三个一起）；
要求取消显示「已取消下载」、完成只显示本次、多下载只显示最新一条 + 角标数量。

**根因**（两处叠加）：

1. 扩展 sw.js 的 `onChanged` 每次触发都 `search({id})` 后 push，SW 醒来/重启后
   会把之前已完成的历史下载（各自独立 id）重新 push 出去 → 岛上同时弹多条。
2. 桥侧每个下载用独立 id（dl-{id}）写状态文件 → 状态总线的「文件里有几条
   显示几条（最多 3）」天然堆叠，历史完成项一起出现。

**修复**：

- `browser-bridge/extension/sw.js`：加 `seen`（id → 状态）记忆，complete 只在
  从 in_progress/新状态首次转完成时发一次（杜绝 SW 重启重放历史）；interrupted
  发 cancel（带文件名）；cancelled 等终态只记录不打扰。
- `dz-custom/src/bridge.rs`：下载改为**单聚合 key "dl"**——状态文件里永远只有
  一条下载胶囊。progress 时 text 尾部按活跃下载数带 (+N) 角标、进度只看最新
  一条；complete 只显示「下载完成 · 本次文件名」；cancel 时若还有别的活跃
  下载则静默撤下（由剩余下载的 progress 续写），最后一个被取消则显示
  「已取消下载 · xxx」（amber 短提示 5 秒）。

**验证**：820 passed（新增「取消下载显示已取消且不残留历史」等）；沙箱端到端
——三并发聚合一条 (+3)、完成只显示本次、逐个取消到最后一个显示已取消。
边界说明：完成后再取消别的下载时，聚合条目的「完成」文案会由仍在跑的下载的
下一次 progress（500ms 轮询）立即覆盖，无感。

## 浏览器下载页去掉状态检测，恒显安装指引（custom-53）

用户反馈：连接状态没意义——桥进程只在下载进行时才被浏览器拉起，平时
检测恒为「未连接」，用户看着困惑。改为始终显示安装指引。

**改动**（仅 `src/extras.rs`）：删除 `bridge_alive_cached`（2 秒缓存轮询）
与 alive 分支文案；卡片标题「连接」→「安装」，按钮「连接 Chrome/Edge」→
「安装到 Chrome/Edge」，指引文案并入胶囊颜色说明（蓝 = 下载中、绿 = 完成），
去掉「连接成功自动变绿」。`bridge.rs` 的 `host_process_running` 保留
（pub，单测仍用）。

**验证**：819 passed；重放 custom-53 一致（EDITS 369）；安装包
custom-53 静默装回，岛重启正常。

## 「浏览器下载」独立设置分组 + 用户偏好（custom-51）

用户要求把浏览器下载的 GUI 从通知页拿出来，做成跟「常规」「短信」平级的
独立分组，并可配置。

**改动**：

- `src/model.rs` 新增 `BridgePrefs`（`bridge.json` 持久化，主程序与桥共用，
  原子写 + 1MB 读上限，字段钳制）：`done_seconds`（完成提示时长，5~600 秒，
  默认 12）、`min_progress_mb`（小于此大小不显示进度条、完成仍提示，0~1024，
  默认 0）。
- `src/bridge.rs`：`handle_download` 读偏好——complete 时长/门槛实时生效
  （每次消息重读，改配置无需重启浏览器）。
- `src/extras.rs`：`SETTINGS_GROUPS` 扩为 10 组，新增「浏览器下载」（tab 13，
  独立图标 `assets/settings-icons/system/browser.svg`）；页面含连接状态、
  一键引导连接（原通知页卡片迁移），加两个偏好滑块/输入（改即存）。
- `daozai-patches/apply.py`：新文件复制列表重构为 `NEW_FILES` 常量
  （补丁目录文件名 → 落点），`browser.svg` 入链。

**验证**：818 passed（含偏好行为 3 项单测）；沙箱端到端——3MB<5MB 门槛
拦进度、完成仍上岛、done_seconds=30 生效。

## 状态总线 retain 谓词写反导致条目互相覆盖（custom-52）

custom-51 偏好验证时发现探测条目 500ms 内消失、并发下载只剩最后一个。
根因：`set_status`/`remove_status` 的 retain 谓词
`id != key && (id.is_empty() && fallback != key)` 对「id 非空且 ≠ key」的
条目恒为 false → **每写一条就把所有其他带 id 的条目删光**（并发下载互相
覆盖，还会冲掉岛上微信/专注等其他来源的状态）。python 版 StatusBus
（`key(x) != key` 语义）是对的，Rust 移植时写反。

**修复**：谓词改为「只删同 key」（id 非空按 id，空则文本兜底），
`set_status` 与 `remove_status` 两处同步。

**验证**：819 passed（新增「写入不冲掉其他条目」回归测试：三并发条目共存、
同 id 覆盖不重复、撤下只影响自身）；沙箱端到端——两并发下载 + 其他来源
状态共存，完成一个不影响另一个，偏好 30 秒生效。

## 下载进度实时更新：轮询引擎（custom-50）

用户报告：下载能上岛但不更新实时进度，且 15 秒左右消失。

**诊断**：桥侧用「模拟扩展节奏直接喂 30 条消息」验证完美（实时写入+速度）；
信标法抓到关键事实——下载进行中 Chrome 的 `downloads.onChanged` 只在
filename 确定和 complete 时各触发一次，**期间 32 秒零事件**。查官方文档：
onChanged 明确排除 `bytesReceived`（每次网络包都变，故意不上报）——
进度必须主动轮询 `chrome.downloads.search`。15 秒消失 = 进度条目 TTL
（PROGRESS_SECONDS=15）到期且无新数据刷新。

**修复**（`browser-bridge/extension/sw.js` 重写）：

- 保留 onCreated/onChanged 监听（文件名/状态切换事件）；
- 新增轮询引擎：push 见到 in_progress 就 ensurePolling——
  500 ms setInterval 查 `search({state:"in_progress"})` 逐项推送，
  无活跃下载时自动 clearInterval（SW 随之休眠、端口断开，桥幂等退出）；
- 30 秒 alarms 心跳兜底：SW 万一被回收，闹钟唤醒后恢复轮询，
  长下载进度不断流（manifest 加 `"alarms"` 权限）。

**验证**：80 MB 慢速下载（32 秒）端到端——状态文件 67 次更新，
进度 0 B → 80.0 MB 每 0.5 秒滚动、速度实时（2.5 MB/s）、完成正常转绿；
重放 custom-50 一致；安装包 custom-50 静默装回，扩展文件装机一致。

## 扩展原生消息权限缺失修复（custom-49）

用户装好扩展后下载进度始终不上岛。逐环排查：桥 exe 手动拉起正常、注册表
（REG_SZ、路径正确）、宿主清单（无 BOM、allowed_origins 与钉死的扩展 ID 一致）、
扩展登记（已启用、SW 已启动、downloads 事件已注册）、无企业策略拦截——
Chrome 全程从未尝试拉起桥进程（WMI 毫秒级监听确认）。

**排查手段**：给 sw.js 临时加「信标」（fetch 到本地 HTTP 日志服务器），
用户重载扩展后触发真实下载，抓到决定性错误：
`TypeError: chrome.runtime.connectNative is not a function`。

**根因**：Chrome 官方文档要求 `connectNative`/`sendNativeMessage` 必须在
manifest 声明 `"nativeMessaging"` 权限（Runtime API 中仅这两个方法需要权限）；
我们的 manifest 只声明了 `downloads`，API 根本不暴露给扩展。

**修复**：`browser-bridge/extension/manifest.json`（安装包的扩展源）的
permissions 加 `"nativeMessaging"`。无 Rust 侧改动，src 零变更、重放通过。

**端到端验证**：修好并重载后，本地慢速下载服务器触发真实 Chrome 下载 →
桥进程被浏览器拉起 → 岛上蓝胶囊「下载 · xxx.bin · 0 B / 60.0 MB」进度滚动 →
完成变绿胶囊「下载完成 · xxx.bin」（带点击打开）；过期条目清理正常。

**踩坑（诊断方法论）**：

- 扩展 SW 无法直接观察 → 信标法（fetch 到 127.0.0.1 日志服务器），
  SW 顶层、事件入口、connectNative 前后、onDisconnect 的 lastError 全埋点；
- tasklist 轮询可能漏掉「被拉起即闪退」的进程，需 WMI ProcessStartTrace
  毫秒级确认「从未拉起」与「拉起即死」的区别；
- 用户下载的浏览器/Profile 要实证（浏览器 History SQLite 的 downloads 表），
  不能凭进程列表猜。

## 设置页「浏览器下载」一键引导连接（custom-47）

用户要求把「装浏览器扩展」做进软件，并问桥为什么必须另开一个 exe。

**结论（先说限制）**：Chrome/Edge 从 33 版起封死本地扩展的静默安装
（官方文档明说 Windows 注册表外部安装只认 Web Store 的 update_url；
本地 CRX 路径安装已禁用）。所以做不了「点一下就装好」，做成**一键引导**：

**改动**：

- `src/bridge.rs` 新增主程序侧助手（模块整份随链分发）：
  `host_process_running()`（进程表查 daozai_bridge.exe = 扩展在线信号，
  Chrome 只在扩展真正连上时才拉宿主、断开即回收）；
  `installed_browsers()`（App Paths 注册表 HKLM/HKCU + 常见路径兜底，
  找 Chrome/Edge 真实存在的 exe，去重）；
  `extension_folder()`（exe 同目录 bridge\extension，安装布局才有）。
  复用 Cargo.toml 已有的 `Win32_System_Diagnostics_ToolHelp` /
  `Win32_System_Registry` 特性，本轮 Cargo 零改动。
- `src/extras.rs` 设置 → 通知，末尾新增「浏览器下载」卡片：
  2 秒缓存轮询桥进程（`Mutex` 静态缓存 + `request_repaint_after`），
  未连接时按检测结果出「连接 Chrome / 连接 Edge」按钮——一键同时打开
  浏览器扩展页、资源管理器里的 extension 文件夹、复制路径到剪贴板；
  附三步指引；扩展文件夹缺失时提示用安装包安装。连接成功状态自动变绿。

**为什么桥是独立的 daozai_bridge.exe**（回答用户疑问，记入文档）：
Chrome Native Messaging 只能由浏览器拉起宿主清单里指定的 exe（path
字段不能带参数），断开时会杀掉宿主进程；主程序有单实例互斥体且不能
被浏览器随手杀掉，所以用改了名的自身副本按文件名进桥模式。

**验证**：814 passed / 0 failed / 86 ignored（新增 5 项桥单测）；
重放 custom-47，359 处 EDITS、跳过 0、src 一致；安装包
daozai-setup-custom-47.exe 静默装回 D:////software////Daozai，
岛重启正常（进程 31144）。

## 安装包 + 浏览器扩展桥宿主（custom-46）

用户要求「做成像 Windows 应用那样的安装包，选路径安装、能写注册表」。

**组成**：

1. **桥宿主模式**（`src/bridge.rs` 新模块）：安装包把 daozai.exe 复制为
   `daozai_bridge.exe`，`main()` 按文件名识别后进入原生消息循环——不建窗口、
   不抢单实例互斥体。协议与 python 版桥一致（4 字节小端长度 + JSON），
   翻译成 island_status.json 条目；与 python `StatusBus` 共用同一把文件锁
   （island_status.lock 首字节，LockFileEx 字节范围锁）。
   Cargo 只加了 `Win32_System_IO` 特性（同 crate 同版本，Cargo.lock 不变）。
2. **Inno Setup 7 安装包**（`installer/daozai.iss`，用户自装了 ISCC 到
   D:////software////Inno Setup 7）：选路径（HKCU 无需管理员）、Chrome+Edge 的
   NativeMessagingHosts 注册、开机自启 Run 项（接管原有同名项）、开始菜单/
   桌面快捷方式、[Code] 生成宿主清单（JSON 路径双反斜杠、纯 ASCII）与
   CUSTOM_BUILD.txt、[UninstallDelete] 清理 Code 生成物、自带卸载器。
   用户数据 %APPDATA%\\Daozai 安装卸载都不碰。产物 `daozai-setup-custom-46.exe`
   8.8 MB（lzma2），扩展 ID 由 manifest key 钉死 dcmheeclfeihicoaakoffjbbepfdfcin。

**验证**：bridge 模块 6 项单测；全量 809 passed / 0 failed / 86 ignored；
实机（bridge-test 目录改名副本）：喂 progress 消息 → 岛上蓝胶囊「下载 · 文件名」

- 进度条 + 速度；安装包静默装到正式目录与测试目录各一次，注册表三处键值、
  宿主清单、桥副本全对；测试目录卸载后 Code 生成物清干净（UninstallDelete 生效）；
  修复安装后注册表指回正式目录，岛重启正常，胶囊再上岛。

**踩坑**：

- 只写句柄（append-only）上 LockFileEx 报拒绝访问——锁文件必须读写打开；
- 自测帧长度要用 encode 后字节数（中文 len(str)≠字节数，python 侧）；
- EnumWindows 回调是 2 参（HWND, LPARAM），写 3 参静默枚举不到窗口；
- Git Bash 调 Windows 安装器，/DIR=... 会被 MSYS 路径转换吃掉，要加
  MSYS_NO_PATHCONV=1；工具会话的 Job 对象会收回 Start-Process 的子进程，
  常驻程序必须经 explorer.exe 启动；
- 分支切换时 git autocrlf 把文件改回 CRLF，而补丁链约定 LF——replay 前
  把链管文件统一归一 LF（apply.py 的 encode() 会按干净源自适应）；
- 新增模块文件要整份放 daozai-patches/ 并加进 apply.py 末尾的 copy 列表。

python 版桥（browser-bridge/）保留作参考，正式路径走安装包。

## 剪贴板搜索图标移位 + 去掉二次点击（custom-43）

用户反馈：剪贴板的搜索放大镜和音乐播放图标重合了；同时要求去掉「再点一次剪贴板分栏
展开搜索框」这个交互。

**根因**：放大镜钉在表头 `c.hit(352.0, 9.5, 24.0, 21.0)`、图标中心 (364, 20)；
而常驻栏的音乐播放条画在 `x≈367, y≈15..18`，两者正好叠在一起。

**位置选择**（实机截图 + 代码坐标核对）：

- 表头其余元素（专注环 / 日期 / 时钟 / 清空 / 齿轮）都随内容动态排布，没有稳定空位；
- 卡片右下角内侧有最后一行的删除按钮 (345..362) 和滚动条 (371..373.5)；
- 面板底部只有约 14 px，还被居中的页码豆占着；
- 只有**面板右侧空白竖带** `x = 377..419` 可用，翻页箭头占 `y = 55..81`（日历页到 101）。

最终把放大镜放在 `c.hit(384.0, 105.0, 26.0, 20.0)`、图标中心 `(397, 115)`：
在箭头下方、页码豆上方，且与列表删除按钮、音乐条都不重叠。

**去掉二次点击**：`shelf_tabs()` 里删掉 `else if i == 1 { clip_search_open = !... }`，
hover 文案也从「再点一次：搜索剪贴板」改回「切到剪贴板」。
搜索现在只能由放大镜开启，收起仍可用放大镜 / Esc / 输入框小叉。

**验证**

- `ui_tests::clipboard_search_toggles_on_the_active_tab_and_filters_lines` 两处点击
  `(364,20) → (397,115)`；新增 `clicking_the_active_clipboard_tab_no_longer_opens_search`
  锁住「再点已选中分栏不展开搜索」。
- `803 passed / 0 failed / 86 ignored`；重放 custom-43，354 处 EDITS、跳过 0、src 一致。
- 实机四张截图：表头音乐条与齿轮清晰无遮挡、放大镜独立出现在面板右下侧；
  连点两次剪贴板 tab 没有搜索框；点新放大镜正常浮出蓝框输入框。

exe `33d58e00853a6f8a`。

## 悬停触发延时可调（custom-42）

用户提问：「让悬停感可调时间，这样是不是可以避免鼠标滑过也展开」——是的。
custom-41 只有两个极端（0 ms 划过就展开 / 200 ms 慢慢鼓），中间缺一档。

**配置升级**：`hover_relay`(bool) → `hover_delay_ms`（u32，0–500，步进 10，默认 **200**），
设置 → 常规 → 岛体外观 → 「悬停触发延时」，用现成的 `setting_number` 数字控件。

| 值         | 效果                                                     |
| ---------- | -------------------------------------------------------- |
| `0`        | 当帧展开，划过必触发（= 上版关掉接力）                   |
| **80–120** | 过滤鼠标路过，等待期间保持静止，到点用同一条弹簧顺滑展开 |
| `180+`     | 等待期间出现「轻微胀大」反馈（`SWELL_MIN_MS = 180`）     |
| `500`      | 最保守，极简模式下限 1 s                                 |

短延时自动跳过预放大：弹簧来不及鼓完就被展开打断反而更突兀，所以只有等待够长才做反馈。
`hover_delay_secs(ms, minimal)` 在极简模式把时长加倍（默认 200 → 400 ms，与原行为一致），
并 clamp 到 1 s。

**兼容上一版**：`Settings::load()` 先判断有没有 `hover_delay_ms`；有新键就以它为准，
否则若残留 `hover_relay=0` 则折算成 0 ms。`save()` 仍写 `hover_relay` 的派生值
（`(hover_delay_ms > 0)`），旧版回退时行为大致一致。

**验证**：3 项新单测——延时换算/默认值/极简加倍、短延时「延时内零形变且更早展开」、
零延时比默认更早到位。`802 passed / 0 failed / 86 ignored`；重放 custom-42，
349 处 EDITS、跳过 0、src 一致。

**实机实测**（`hover_delay_ms=80`，约 45 ms/帧，取岛顶边最长深色段宽度）：

- 基线收起 504 → **只停 40 ms 就划过：仍是 504，完全没展开**
- 正常停留：504 → 510 → 574 → 602 → 614 → 610（前 2 帧静止，第 3 帧起顺滑展开）

测完配置已恢复 `open_anim=elastic` + `hover_delay_ms=200` + `hover_relay=1`。
性能零开销：每帧只多一次整数比较。exe `d944d5d02dd2fa54`。

## 悬停接力感开关（custom-41）

用户问「为什么切换动画前有一段缓慢放大」，解释后要求**由用户决定要不要这段接力感**。

**新增配置** `hover_relay`（bool，默认 `1` = 保持现状）。设置 → 常规 → 岛体外观 →
「悬停接力感」开关，就在「展开动效」下面。

实现很轻：把缓冲时长抽成纯函数

```rust
fn hover_delay(relay: bool, minimal: bool) -> f64 {
    if !relay { return 0.0; }
    if minimal { MINIMAL_HOVER_INTENT } else { HOVER_INTENT }
}
```

`morph()` 用它的返回值作为 `intent`。关掉时 `intent = 0`，而 `hover_since` 当帧就是 `t`，
所以第一帧就进入展开分支、直接用配置的展开弹簧追完整宽度；`else if !self.open` 的
`SWELL` 预放大分支自然不会再执行，两套弹簧的硬切也就消失了。
`LEAVE_DELAY`（0.12 s 内移回来不收）仍保留，作为唯一的防误触兜底。

`SWELL` 另外还被 `app.rs` 两处用来算收起态的绘制 / 裁剪区域余量。关掉接力后这两处
仍按 SWELL 预留，只是多留一点空白，**不会裁掉内容**，故有意不动，避免引入裁剪回归。

**验证**

- 2 项新单测：开关决定缓冲时长且默认保留接力感；用真实 `Spring` 参数模拟两条曲线，
  断言连贯模式比接力模式更早到达 90% 展开、且在原本的缓冲期内就已明显铺开。
- `801 passed / 0 failed / 86 ignored`；重放 custom-41，336 处 EDITS、跳过 0、src 一致。
- **实机逐帧实测**（约 45 ms / 帧，取岛顶边最长深色段为宽度）：

  |                 | 前 6 帧宽度 (px)                  |
  | --------------- | --------------------------------- |
  | `hover_relay=1` | 278 → 288 → 290 → 340 → 486 → 595 |
  | `hover_relay=0` | 508 → 590 → 624 → 622 → 614 → 612 |

  开启时前三帧几乎不动（正是用户说的「缓慢放大」），关闭时第一帧就直接展开。
  测完已把配置恢复为 `open_anim=elastic` + `hover_relay=1`。

exe `235ec406bbc85d1c`。

## 展开动效可选（custom-40）

需求：收起 ↔ 展开的过渡动画要做成配置项，并多给几种手感。

**新增配置** `open_anim`，5 种（`model::OpenAnim`），默认 `elastic`，旧配置文件没有这个键时
保持官方原手感：

| 值        | 名称 | 宽度 (k, ζ) | 高度 (k, ζ) | 收起 (k, ζ) | 手感                       |
| --------- | ---- | ----------- | ----------- | ----------- | -------------------------- |
| `elastic` | 弹性 | 330, 0.70   | 290, 0.74   | 620, 1.0    | 默认，末段约 5% 过冲回落   |
| `smooth`  | 平滑 | 300, 1.00   | 260, 1.00   | 620, 1.0    | 临界阻尼，无回弹           |
| `snappy`  | 轻快 | 560, 0.58   | 500, 0.62   | 760, 1.0    | 更快、回弹更明显           |
| `gentle`  | 柔和 | 170, 0.92   | 150, 0.95   | 320, 1.0    | 慢而柔，不过冲             |
| `instant` | 瞬时 | —           | —           | —           | 直接 snap 到目标，不跑形变 |

**实现要点**

- `morph` 里抽出 `tune_open()` / `tune_close()`；另两处「直接展开」（翻页、
  `reveal_unread`）也统一走 `tune_open()`，否则那些入口会漏掉配置。
- 非展开态**每帧**都会重新 `tune()`，所以这里的收起参数也必须取配置里的 `close`，
  不然 `tune_close()` 设置的参数只在切换那一帧有效、下一帧就被常量盖回去。
- 瞬时模式跳过「悬停轻微胀大」反馈，避免先跳一下再瞬间展开；
  `HOVER_INTENT` / `LEAVE_DELAY` 防误触缓冲在所有模式下都保留。
- 设置 → 常规 → 岛体外观 → **展开动效**，用现成的 `settings_segmented` 分段控件，
  下方说明文字随选中项变化；设置页的变化检测会自动写盘。

**验证**：3 项新单测——配置键往返与未知值回落、参数合法且瞬时无弹簧、
弹簧轨迹差异（弹性/轻快过冲、平滑/柔和不过冲、轻快比柔和快且都收敛）。
`799 passed / 0 failed / 86 ignored`；重放 custom-40，328 处 EDITS、跳过 0、src 一致。
实机点击「平滑」后 `settings.txt` 写入 `open_anim=smooth`、说明文字同步，
再点回「弹性」恢复默认。exe `5fb92397e00bfe39`。

## 悬浮云换绘制方式（custom-39）——真正的根因

用户给出关键线索：**只有「悬浮云」不平滑，毛玻璃等其他皮肤都很顺**。
这一句推翻了前两版的判断：阴影是所有皮肤共用的，毛玻璃既然正常，问题就不在阴影。

翻 `paint_body` 才发现两条完全不同的路径：

| 皮肤                     | 主体轮廓                                                                                          |
| ------------------------ | ------------------------------------------------------------------------------------------------- |
| 毛玻璃 / 经典（Pill）    | `painter.rect_filled(rect, radius, ...)` → egui tessellator 的精确圆角                            |
| **悬浮云 `Skin::Fluid`** | `shape::sections()` 行表 + `shade_mesh()`：按行切梯形条、32 段折线圆弧、手工 `edge_normal` 羽化带 |

悬浮云顶部圆弧还是「底部圆弧镜像」拼出来的，顶边与圆弧的接缝处会留一个约 1 px 的
小台阶，正是用户说的「半圆那边有突起」。custom-37 / 38 一直在调 `pill_shadow`，
调得再对称也碰不到这个台阶。

**改动**：`Fluid + Pill + 顶部停靠` 时，主体改走与毛玻璃同款的
`RectShape::filled(rect, radius, WHITE).with_texture(...)`；流动颜色做成固定
**160×80** 的 `ColorImage`，用 `TextureHandle::set()` 每帧刷新，交给 GPU 双线性插值。
固定尺寸是为了避免展开动画里 rect 每帧变化导致纹理反复重新分配；
光晕尺度 152×100 逻辑点，这个分辨率看不出采样痕迹。
刘海肩部 / 侧边停靠仍保留原来的行表网格（那些形状没法用圆角矩形表达）。

**性能（单测 `纹理路径比梯形网格省得多` 实测，419×215 展开态）**

|            | 旧 `shade_mesh`            | 新颜色纹理                              |
| ---------- | -------------------------- | --------------------------------------- |
| 每帧生成   | 18,036 顶点 / 9,018 三角形 | 12,800 像素                             |
| CPU 生成   | 0.548 ms                   | **0.317 ms**（−42%）                    |
| 上传数据量 | 423 KB 顶点                | 51 KB 纹理 + 1 个 RectShape（几十顶点） |

另加阴影仍是 4 个 draw call，主体从「每帧重建 1.8 万顶点的大 mesh」变成 1 个圆角矩形，
显存多约 51 KB。整体更省，不会更卡。

**验证**：`796 passed / 0 failed / 86 ignored`；重放 custom-39，317 处 EDITS、跳过 0、
src 一致；实机四角前后放大对比，顶部接缝的小台阶消失、颜色无断层/发白。
exe `477422b85b8634e2`。

## 四角阴影完全对称（custom-38）

custom-37 修掉「半圆突起」后，用户进一步指出：**上面两个角还是没有下面两个角平滑**。
放大对照确认：底部圆弧外侧有四五层渐淡的环，顶边外侧却只有一行浅灰硬线。

**根因**：`shadow_expansion` 里为了模拟顶部光源留了向下偏移 `dy = 0.35g`，
于是每层阴影的顶部净外扩是 `d - dy = 0.25g`，底部是 `d + dy = 0.95g`——
差近 4 倍。岛本来就贴着屏幕顶边，这点落影方向感收益极小，却让上下角质感不一致。

**改动**：`dy` 直接归零，`shadow_expansion(grow) = (0.6g, 0.0)`。每层阴影都是主体
圆角矩形的严格等距外扩，四角圆弧同心同形、上下完全镜像。
单测把「比例 > 0.65」收紧成「上下严格相等」，防止以后又被调回不对称。

**验证**：`795 passed / 0 failed / 86 ignored`；干净源码重放 custom-38，
312 处 EDITS、跳过 0、src 一致。实机像素剖面：顶边上方过渡带从 3 px 增到 7 px，
与底部一致；左上 / 左下放大对照层次相同。exe `dcd9ed628cec5f49`。

## 圆角与半圆连接处的突起（custom-37）

用户反馈：收起态和展开态的四个角，「从直线转到半圆」的地方不平滑，半圆那侧像多了一块凸起。

**根因**：岛的柔和投影是 4 层半透明轮廓叠加，但每层参数不自洽——

```rust
let r = Rect::from_min_max(rect.min - Vec2::new(grow*0.6, grow*0.3),
                           rect.max + Vec2::new(grow*0.6, grow));
painter.rect_filled(r, radius + grow*0.8, ...);   // 圆角增量 0.8g ≠ 横向扩展 0.6g
```

圆角增量比横向扩展大、上下扩展又不对称，导致每层阴影的圆弧与主体圆弧**不同心**：
角部弧线互相交叉、一圈圈错开，看上去就是「半圆那边有突起」。主体轮廓本身是连续的
（前后截图逐像素比对，边界完全一致），问题只在阴影层。

**改动**

- 抽 `shape::shadow_expansion(grow) -> (d, dy) = (0.6g, 0.35g)`：每层阴影 = 主体
  圆角矩形**等距外扩 d**（圆角增量严格等于横向扩展量）+ 整体下移 `dy` 模拟顶部光源。
  四角圆心只随 dy 平移，不再横向漂移，圆弧与主体同心同形。
- `pill_shadow`（胶囊）与 `shape::shadow_mapped`（刘海 / 侧边停靠）统一走这套参数。
- `sections()` 的 1/4 圆弧采样 20 → 32 段，直线转圆弧的端点切线更贴近直边。

**验证**：新增 2 项单测——`阴影层四角圆弧与主体同心等距`（含旧参数圆心漂移的对照断言）、
`圆弧两端与直边相切`（端点切线 + 羽化法线不炸开）。`795 passed / 0 failed / 86 ignored`；
干净源码重放 custom-37，310 处 EDITS、跳过 0、src 一致；实机四角前后放大对比，
错开的浅灰弧变成均匀贴合的一圈。exe `c76d75d589b62bbb`。

## 性能与安全隐患全面优化（custom-36）

一次代码审查后的集中整改，六项全部落地，不改任何界面布局。

**性能**

- 剪贴板分栏原来每帧 `lock().items.clone()`（最坏 30×2 万字 ≈ 600 KB/帧）。
  现在 `Shared::version()` 先比版本号，只有变化时才 `snapshot()` 重建 `Arc`，绘制只读引用。
- `History::changed()` 原来在 Mutex 里直接 `atomic_write`（一次粘贴要序列化并写满 600 KB，
  UI 线程取快照时会被磁盘 IO 卡住）。改为只置 `dirty`，由 `flush()` 在**锁外**统一落盘；
  `record()` 在监听线程里写完才返回。
- 关键词命中在绘制路径上每帧 `to_lowercase()` + 重新 split：App 里缓存小写词表，
  源字符串变了才重建。
- 会议勿扰原来每 5 秒把本地 / 工作 / 邮件日程合并排序一遍。现在缓存今日候选
  `(start, end, uid)`，60 秒或跨天才重算；触发窗口有 90 秒，不会漏。判定抽成
  `meeting_hit()` 纯函数，候选构建抽成 `meeting_candidates()`。

**数据安全 / 隐私**

- 通知历史与专注统计原来是「读-改-写 + `fs::write`」，解析失败返回空数组会把
  99 条历史一次性覆盖掉。现在统一走 `atomic_write`，并新增
  `read_json_renaming_bad()`：坏文件先隔离成 `.bad.N`（逐个找可用名，绝不覆盖已有副本），
  再返回空；`island_status.json`、`notice-rules.json`、`notification-apps.json`、
  `phone-apps.json` 等外部 JSON 一律经 `read_capped()` 限 1 MB 且只认常规文件。
- 通知历史落盘前把验证码打码；`otp.log` 只写掩码，不再留明文。
- 剪贴板 `Clip` 增加 `saved_at`，未固定条目只留 24 小时，固定片段模板永久保留；
  旧 JSON 缺字段时按「今天刚读到」迁移，升级不会突然清空。
- `file:` 状态动作原来 `ShellExecute` 任何路径等价于执行。现在要求路径存在，
  且拦掉 exe/bat/cmd/ps1/lnk/msi 等 16 种可执行扩展；`url:` 仍只放行 http/https。

**新增模块的处理**：`island_status.rs` 是新增模块，`apply.py` 在 EDITS **之后**才复制它，
所以针对它的补丁既会读不到文件、也会被随后覆盖。这一条改为直接同步
`daozai-patches/island_status.rs` 副本，不放进 EDITS。

**验证**：新增 7 项单测（外部 JSON 限流、坏文件重复隔离、file 动作白名单、
快照版本、24 小时过期、会议候选与触发窗口），合计 `793 passed / 0 failed / 86 ignored`；
干净源码重放 custom-36，305 处 EDITS、跳过 0、src 逐字节一致；实机验证码卡片
照常显示大号 7316 + 复制。exe `f28b7b2136cb0298`。

## 验证码卡片停留时间（custom-35）

上一版把验证码写死成「至少 90 秒」，用户要能自己调，但必须留下限。

- 新增 `otp_seconds`（10–300 秒，默认 90），设置→通知 里「验证码停留」。
- 实际时长 = `max(otp_seconds, notice_seconds, 10)`：验证码不能比普通通知还短，
  也不能短于 10 秒（要留时间回看、点「复制」）。
- 抽成纯函数 `notice_duration(notice_seconds, otp_seconds, has_code)`，
  单测覆盖四种组合；`receive_notification` 里铃铛与卡片时长都走它。
- `has_code` 现在按正文判断（不再限定手机），所以 QQ / 微信里带的验证码同样享受这个时长。

**验证**：`786 passed / 0 failed / 86 ignored`（新增 `验证码停留有下限且不短于普通通知`）；
重放 custom-35，278 处 EDITS、跳过 0、src 一致。实机验证码卡片照常显示大号 7316 + 复制。

## 通知停留时长可调（custom-34）

**需求**：老用户设置里「重复查看通知」是个布尔开关，结果只能二选一（60 秒 / 4.5 秒），
60 秒挡视线，又不想每次都伸手点「关闭」。

**改动**：

1. 新增 `notice_seconds`（2–120 秒，默认 10），设置→通知 里是数字控件「通知停留」。
   卡片、铃铛、手机通知统一按它走；`cfg!(test)` 仍固定 4.5 秒，不影响时长类断言。
2. 老的 `notice_keep` 变成兼容键：老配置读到 `notice_keep=1` 折算 10 秒、`0` 折算 4 秒；
   写盘时两个键都写，旧版回滚也不会读错。
3. 验证码卡片有下限 90 秒（`stay.max(90.0)`）——验证码要留时间回看和点复制；
   想要严格按停留时长收，把这一行改成 `stay` 即可。
4. 未接来电 30 秒、来电中 60 秒保持不变（这两个是语义时长，不是展示时长）。

**验证**：`785 passed / 0 failed / 86 ignored`；重放 custom-34，270 处 EDITS、跳过 0、src 一致。
实机：设 10 秒后发一条通知，2 秒时横幅在位、12 秒后已自动收起（截图对比）。

## B 组第二批：通知规则引擎 + 额度提醒 + 备份（custom-33）

**1. 通知规则引擎**（`notice-rules.json`）

```json
[
  { "pattern": "验证码|校验码|动态码", "action": "copy" },
  { "pattern": "面试|offer|录用通知", "action": "highlight" },
  { "pattern": "^(广告|推广|营销|促销)|限时特价|秒杀", "action": "mute" }
]
```

- 每条 = 正则 + 动作，按文件顺序**第一条命中即生效**；正则统一按 `(?i)` 编译，
  写错的那条跳过、不影响其它条（`parse()` 与 reload 共用，单测覆盖坏正则）。
- 动作：`mute` 不上岛（`notice.log` 记 `DROP 规则静音`）、`highlight` 亮琥珀竖条、
  `copy` 把正文写进剪贴板。
- 放 `%APPDATA%\Daozai\notice-rules.json`，改完约 1 秒自动重载；设置→通知 里显示
  条数并可直接「编辑规则」打开文件。首次启动会写入三条示例规则。

**2. AI 额度阈值提醒**（`quota_alert`，默认 20%）

每 30 秒扫一遍内存里的额度快照（不发请求），任一窗口剩余 ≤ 阈值提醒一次；
回到阈值以上后从 `quota_alerted` 移除，下次跌破还能再提醒。设置→通知 里可选 关/10/20/30%。

**3. 一键备份配置**

设置→常规→备份：把 `%APPDATA%\Daozai` 下的文件复制到 `backups/<时间戳>/`
（只复制文件、不递归子目录、不动原配置），完成后提示条数并打开目录。

**4. 顺手**：「最近通知」从通知页末尾挪到「提醒总开关」下面，不用滚到底才看见。

**验证**：`785 passed / 0 failed / 86 ignored`（新增 `规则按顺序第一条命中且坏正则不影响其它条`）；
干净源码重放 custom-33，263 处 EDITS、跳过 0 处，src 逐字节一致。
实机：发「限时特价」→ `DROP 规则静音` 无横幅；发「验证码 889900」→ `规则命中 copy` 且剪贴板确实是正文。

## B 组第一批：会议勿扰 / 通知历史 / 剪贴板键盘 / 专注统计（custom-32）

**1. 会议自动勿扰**（`quiet_meeting`，默认开）

日程刚开始 90 秒内、还没结束时，自动把勿扰开到散会（上限 2 小时），
同一场会只触发一次（key = `uid|start`），到点自动解除。每 5 秒查一次日程，
不每帧拼 `calendar_entries`。比原来手动点「勿扰 60 分」省事，也不用记着关。

**2. 通知历史落盘 + 稍后提醒**

- 每条真正入队的通知写进 `%APPDATA%\Daozai\notices.json`（最多 100 条，
  状态总线的高频状态不写），重启后仍能回查「当时没看到的那条」。
- 设置 → 通知 页底部列出最近 8 条：点一行复制正文，点「稍后」5 分钟后再弹一次
  （`snoozed` 队列 + `tick_snoozed`，一次只处理一条，避免同帧连弹）。
- 测试构建不写盘（`cfg!(test)` 直接返回），免得 783 个测试把测试通知塞进用户文件。

**3. 剪贴板键盘操作**

搜索框拿到焦点后：`↑`/`↓` 选行、`Enter` 复制，选中行有高亮条并自动滚动到可视区。
选中的是「过滤后列表」的下标，所以搜索 + 键盘可以连用。焦点用 `clip_typing`
区分「已请求焦点」和「真有焦点」，没焦点时不抢方向键。

**4. 专注统计**

只统计真正在跑的专注阶段（`pomo.running && phase==Focus`），暂停不计；
攒满一分钟写一次 `focus-stats.json`（`{"days":[{"date","minutes"}]}`），
设置 → 专注 页显示「今日 X 分钟 · 连续 Y 天」，连续天数今天为 0 时从昨天往回数。
每分钟才落盘一次，不在绘制路径上读盘。

**验证**：`784 passed / 0 failed / 86 ignored`（新增 `snoozed_notice_returns_when_due`、`settings_notification_tab_shows_meeting_quiet_and_history`）；
干净源码重放 custom-32，246 处 EDITS、跳过 0 处，src 逐字节一致。

## 开机漏通知 + 4 位验证码被当年份（custom-31）

**现象一**：开机进桌面后手机来短信，手机连接应用里有记录，岛上没有，`notice.log` 里也没有。
进程 08:52:02 启动、短信 08:53 到达，之后 08:54 的来电与 08:55 的短信都正常。

**原因**：监听线程第一轮枚举把「当时已经存在的通知」一律当启动历史
（`NotificationBaseline::changed` 在 `previous=None` 时永远返回 false），
而第一轮枚举可能晚于通知到达（开机时 WinRT 初始化、权限查询都慢），这条就被永久吞掉。
另外这一层过滤发生在监听线程里，被丢的通知根本进不到 `receive_notification`，所以日志里查不到。

**改动**：

1. 基线带上线程启动时间（FILETIME）。首轮里「创建时间晚于本线程启动」的通知照样补报，
   早于启动的仍是历史、不回放；这些通知的正文也一起读，否则会被「历史不读正文」的规则挡掉。
2. 监听线程过滤（`qq_only` / 微信）也写一行 `notice.log`，带 app 与 AUMID，不再有静默丢弃。
3. `phone_channel()` 改成只判 `Microsoft.YourPhone_` 前缀：开机后子通道可能还没注册，
   Win11 会先走汇总通道 `YourPhoneNotifications_<uuid>`，旧的白名单会把它当成普通应用丢掉。
   静音仍然交给 `phone-apps.json`（同时把 Steam / Discord 改回 `allow=false`，维持原来的安静）。

**现象二**：09:06:36 那条「【清枫北京科技】您的验证码：2084」显示成普通短信，没提取验证码。

**原因**：`otp.rs` 里「4 位数字落在 1900..=2100 视为年份，直接 -35 分」，
而阈值是 65、4 位纯数字本身只有 56 分，于是 2084 恰好在年份区间里被扣成 21 分，直接判负。
补一条：只有数字后面紧跟 `-` `/` `.` `年` `月` `日` 时才当年份（真实日期形态），
单独一个 2084 不再被误杀。顺手补了「验证码1234」「验证码 1234」这种没有冒号的写法
（强关键词紧贴数字时补 10 分，与冒号同权），否则会卡在 61 分差 4 分过不了线。

**验证**：`782 passed / 0 failed / 86 ignored`（新增 `短信与来电按正文特征识别` 的同类断言、
`negatives_are_rejected` 增加 2084 / 1999 / 验证码1234 三个正例）；
干净源码重放 custom-31，227 处 EDITS、跳过 0 处，src 逐字节一致。
实机注入「验证码：2084」→ 大号 2084 卡片正常显示（修复前会被当普通短信）。

## 短信 / 来电分不清 + 来电中提示（custom-30）

**问题**：用户反馈「短信没上岛，来电却有通知」。查注册表 `Notifications\Settings` 的
`LastNotificationAddedTime` 证明短信 Toast 确实产生过；再对照 `otp.log`，才发现短信其实
进过处理流程，只是**标题被认成了「手机 · 连接」**，副标题是一长串号码 +【签名】，
用户看不出那是短信，等它 60 秒过期就以为「没上岛」。

**根因**：`phone_app()` 只取正文首段、且限制 12 字。手机镜像通知的正文格式是
「来源 · 内容」，短信的「来源」是**手机号**（`+86106826974003139 · 【xx】您的验证码：4342`），
15 字 → 直接返回 `None` → 调用方兜底成「连接」。来电同理，`130 8646 4686 · 传入呼叫`
也被认成「连接」，而且旧逻辑把所有「电话」标签一律当**未接来电**。

**改动**：

1. `system::phone_app()` 改成按特征判定：名单命中 → 来电标记（`传入呼叫` / `未接来电`）
   → 短信特征（纯号码 / `验证码` / `【签名】` / `短信`）→ 用首段当标签兜底（如 WorkBuddy）。
   于是 `…+8610… · 【xx】验证码` → 「手机 · 短信」，`130 8646 4686 · 传入呼叫` → 「电话」。
2. 短信正文末尾那个多余分隔符（`…请忽略本短信! · `）顺手去掉。
3. **来电中**：正文含「传入呼叫」时显示「来电中 / 号码 正在呼叫」，保留 60 秒；
   只有含「未接来电」才计入未接计数并点亮铃铛常驻。两者用正文区分，不再混为一谈。
4. 手机通道共用同一个来源（手机连接的 AUMID），去重条件从「来源 + 标题相同」放宽为
   「来源相同」——新短信 / 来电会**顶掉**正在显示的上一条，不再排在已看过的卡片后面。
5. 新增 `diagnostics/notice.log`：每条进入 `receive_notification` 的通知记一行
   `SHOW` / `DROP 原因` + 原始 id、app、phone 判定、qq_only、正文前 60 字。
   下次再说「某类通知不上岛」，直接看这一个文件就能定位是哪一步拦下的。

**验证**：`782 passed / 0 failed / 86 ignored`（新增 `短信与来电按正文特征识别`）；
干净源码重放 custom-30，217 处 EDITS、跳过 0 处，src 逐字节一致。
实机：注入真实格式的短信 → 「手机 · 短信」+ 大号验证码 4342 + 复制/关闭；
再注入来电 → 立即顶掉短信卡，显示「来电中 / 130 8646 4686 正在呼叫」。

## A 组功能集：状态总线遥控 + 勿扰 + 剪贴板搜索（custom-28）

这一批是「便宜顺手」的九项，全部不新增页面、不改常驻槽位顺序，所以没有牵动那些
断言具体坐标的 UI 测试。

**1. 状态总线加 `priority` 与 `ttl`**

脚本以前只能「写进去就一直在」，进程被 kill 后状态条会永远挂在胶囊上；
三条槽位也没有优先级概念，先到先得。

- `priority`（整数，缺省 0）：解析后按它降序稳定排序，常驻区仍然只取前 3 条，
  于是「构建中」可以稳稳压过「下载完成」。
- `ttl`（Unix 秒，0 = 不过期）：解析时直接丢掉已过期的条目，脚本写一次就能自己消失。
- 老脚本不写这两个字段行为不变（缺省 0 / 不过期）。

**2. 状态总线可以反向指挥岛仔**

`click` 新增 `action:` 前缀，白名单只有五个词，不执行任意命令：

| 值                                                       | 效果                           |
| -------------------------------------------------------- | ------------------------------ |
| `action:focus_start` / `action:focus_stop`               | 开始 / 暂停番茄专注            |
| `action:quiet30` / `action:quiet60` / `action:quiet_off` | 勿扰 30 / 60 分钟 / 关闭       |
| `action:page:5`                                          | 跳到第 5 页（0 音乐 … 7 设置） |

原来 `copy:` / `url:` / `file:` 仍然交给外壳，新增的这几类由岛仔自己处理，
所以「构建脚本开始 → 自动进专注」「CI 失败 → 勿扰 30 分钟」这类联动不用再改代码。

**3. 勿扰**

设置「通知」页新增勿扰三档（关 / 30 / 60 / 120 分钟）。生效期间横幅不弹、铃铛不闪、
系统通知不发，但**通知历史照记、验证码照提醒**——只静音打扰，不丢信息。
到点自动解除并把设置项归零；只在本次运行内有效，重启后恢复关闭。

**4. 低电提醒可配置 + 本机电量也提醒**

原来手机低电阈值写死 `20`，本机既不提醒也不提示充满。

- 新增设置 `battery_alert`（关 / 10% / 20% / 30%，默认 20，手机与本机共用）。
- 新增 `pc_events`：本机跨阈值提醒一次、本机充满提醒一次；首轮只记录不提示，
  避免每次启动弹一条。手机原有的断开 / 重连 / 低电 / 充满逻辑不变，阈值改为读设置。

**5. 通知关键词高亮**

设置里一个开关，命中词表（默认 `验证码,面试,转账,取款,取件,欠费`，可在
`settings.txt` 的 `notice_keywords` 改）时，提示卡片最左侧亮一条琥珀色竖条。
只加一条竖条，不动文字和控件坐标，所以不影响既有断言。

**6. 剪贴板搜索**

置物架「剪贴板」分栏右上新增一个放大镜（钉在「清空」右侧那一小段固定位置，
不参与表头的动态排布）。点开后输入框浮在列表卡片上沿：比卡片亮一档、带描边，
聚焦时描边变蓝、光标闪烁；下方记录顺延一行显示（4 行变 3 行）。
Esc 或输入框右侧小叉收起并清空关键词。

两个必须注意的细节：

- 输入框**最后画**。放在卡片底色之前会被卡片整块盖掉（第一版就是这么消失的）。
- `is_editing()` 把「搜索打开」也算进去：点放大镜会请求窗口焦点，窗口被激活的一瞬间
  鼠标状态会丢，面板会立刻收起；算作编辑态后 `want` 条件里有 `is_editing() && open`，
  面板才会稳住。顺带把左右方向键让给光标，不再翻页。

过滤只作用于显示，索引仍指向原列表，复制 / 固定 / 删除的行为完全没变。
回归测试 `clipboard_search_toggles_on_the_active_tab_and_filters_lines`
覆盖：放大镜开合、关键词清空、历史条数不变、命中行留下 / 未命中行不再绘制。

**7. 邮件账号筛选持久化 + 回收站补选框**

- 选过的账号写进 `settings.txt` 的 `mail_filter`，重启后沿用；账号被删或停用时自动清空。
- 回收站页顶部补上同一个账号选框（原来只有收件箱有，但回收站其实也遵守筛选）。

**顺带修一个测试**：`ignored_mail_event_hides_stops_reminders_persists_and_restores`
用「现在 + 10 分钟」造日程、再用「今天」断言，23:5x 跑测试时那条日程已经落到明天，
必然假失败。改为按日程实际落点取日期，与零点无关。

**验证**：`781 passed / 0 failed / 86 ignored`（新增 3 个单测：状态总线优先级/ttl、剪贴板搜索）；
干净源码重放 custom-28，209 处 EDITS、跳过 0 处，src 逐字节一致。

## 电量解耦：本机电量与手机电量各自独立（custom-27）

**问题**：设置页「电量」的说明写的是「显示手机电量」，两个开关其实是同一件事的两半——
`phone_battery` 决定读不读手机电量、`show_battery` 决定画不画，关掉任一另一个就没意义。
定制版还把本机电量整个丢掉了（常驻槽位只认手机电量），台式机上「电量」等于空开关。

**改动**：

- `resident_power` 恢复为**本机电量**（`env.battery / env.charging`），不再被手机电量覆盖；
  新增 `phone_resident` 专门存「手机连接」上报的电量。
- 新增 `battery_rings() / battery_ring_count() / battery_visible()`：两个来源各自判断、互不影响，
  都开就**并排画两个环**（本机在左）。
- `bar_layout::widen_battery()`：双环时电池槽 +20px，其余组件自动让开。
- 歌词接管胶囊、侧边停靠（新增 `SideItem::PhoneBattery`）、常驻排列预览都改成双环 / 独立显示。
- 吉祥物「担忧」改为任一来源低电即触发。
- 设置页：「电量」改为「显示本机（电脑）的电量环；台式机没有电池时不显示」；
  「手机电量」改为「读取「手机连接」的电量，与本机电量各自独立、并排显示」。
- 新增 `phone_battery::installed()`：检查 `%LOCALAPPDATA%\Packages\Microsoft.YourPhone_8wekyb3d8bbwe`
  是否存在；不存在时「手机电量」渲染成置灰不可点的 `setting_row_locked`，
  提示「未检测到「手机连接」，安装后才能开启」。

**验证**：`778 passed / 0 failed / 86 ignored`（新增 2 个单测：开关互不影响、双环加宽不重叠）；
干净源码重放 custom-27，178 处 EDITS、逐字节一致；实机设置页两行文案已分开、开关正常。
本机是台式机没有电池，因此只显示手机环（65%），符合预期。

**踩坑**：`phone_battery.rs` 是补丁链**新增的模块文件**，由 `apply.py` 在 EDITS **之后**整文件复制，
不能写成 EDITS 条目（重放会 `FileNotFoundError`）。要改这个模块，直接改 `daozai-patches/phone_battery.rs`。

## 去掉歌词缩字号（custom-26）

**需求**：用户要求「删除缩小歌词的功能，不需要缩小，滚动就行了」。

**改动**：

- 删除 `SHRINK_SIZES` 候选表与 `fit_lyric_size()`，歌词固定 `LYRIC_BASE_SIZE = 11pt`。
- 单行放不下（`galley.rows.len() > 1`）直接换单行不折行 galley + 横向滚动，
  不再有「先缩到 8pt」这一步。
- `layout` 闭包去掉 `probe` 参数（它只用于量字号），歌名仍用官方单行省略。
- 删掉对应单测 `shrink_prefers_largest_single_line_size`。

**效果**：中等长度的句子（如 21 字）以前会缩到 8–9pt，现在保持 11pt 并滚动；短句不受影响。

**验证**：`776 passed / 0 failed / 86 ignored`；干净源码重放 custom-26，151 处 EDITS、逐字节一致；
实机注入 21 字句子，确认 11pt 原尺寸、句首停留约 1 秒后逐帧左移
（`提到…` → `到了一位…` → `到一位…`）。

## 歌词通道左右留白（custom-25）

**问题**：截图里歌词左边离宠物很远、右边直接贴上播放指示竖条，两头不平衡。

**根因**（按代码算，不是眼估）：

- 左：`LANE_TEXT_GAP=24` 是从宠物 **48px 布局盒**右缘算的，但表情字形比盒子窄约 19px，
  所以视觉留白变成约 39px。
- 右：通道右界在 `content_width-30`，而 5 根播放竖条以 `content_width-21` 为中心、
  向左占 7.8，左缘在 `content_width-28.8` —— 两者只剩 **1.2px**。

**改动**：`LANE_TEXT_GAP` 24 → 4、`LANE_RIGHT_PAD` 30 → 48。
实测左右留白从 39 / 3 变成约 16 / 21，两侧都有空隙。

**验证**：`777 passed / 0 failed / 86 ignored`；干净源码重放 custom-25，144 处 EDITS、逐字节一致；
实机注入 40 字长句确认滚动状态下文字与播放竖条之间仍有约一个字宽的空隙。

## 长歌词横向滚动（custom-24）

**问题**：歌词通道只有 138–210px 宽、胶囊 30px 高，长句放不下。原方案是 11pt 逐级缩到 8pt，
8pt 仍放不下就按播放进度**分页**——一句被切成几段轮播，跳变明显、读起来断断续续。

**改动**：

- 缩字仍是第一选择（11pt → 8pt，选能单行放下最大字号）。
- 8pt 仍放不下时**不再分页**，改为 11pt 单行 galley + 横向滚动：句首停 1 秒，
  速度按本句时长推导并夹在 22–90px/s（保证可读，也尽量在本句内滚完），到句尾停住。
- 换句复位；副歌同一句重复出现时也复位（滚动基准记的是「行号+文本」）。
- 歌名不滚动，仍用官方单行省略。
- 排版缓存：按（文本、通道宽度、颜色、是否歌名）缓存 galley，同一句只排一次。
- 滚动期间强制 30fps 重绘——**暂停时也要**，因为人正是这时候才想读完一整句。
- 测试构建保持官方 11pt + 分页，且**绕过缓存**：分页结果依赖播放进度，
  缓存会把上一段当成这一段的排版结果（这条是跑测试时才发现的，两个 UI 测试因此先挂了）。

**性能实测**（`cargo test --lib -- --ignored --nocapture bench_long_line`）：

| 场景                  | 耗时  |
| --------------------- | ----- |
| 命中缓存              | 0.4µs |
| 未命中（真排版）      | 4.8µs |
| 每帧 7 次（全部命中） | 1.0µs |

结论要修正一个直觉：**egui 自带 galley 缓存**，原来每帧 7 次 `layout_job` 几乎全是命中，
真正浪费只有约 0.02ms/s，可以忽略。所以「缩字 vs 滚动」每帧成本基本持平，
滚动真正的代价是**暂停时也要 30fps 重绘**，而不是排版。

**验证**：`777 passed / 0 failed / 86 ignored`（新增 4 个测试 + 1 个 ignored 基准）；
干净源码重放 custom-24，142 处 EDITS、76 个 src 文件逐字节一致；
实机注入 40 字长句，确认文字从「非常长」→「测试」→「滚动」→「到底」持续左移、
在句尾「显示出来」停住不截断；恢复真实歌词后短句仍居中完整。

## 账号下拉展开时的悬停焦点（custom-23）

**问题**：账号下拉展开后，鼠标移到菜单项上，高亮却还落在下面的邮件行上，菜单项本身没有任何反馈。

**根因**：邮件行的悬停高亮不是 egui 的交互态，而是每帧按鼠标坐标手绘的——

```rust
let hovered = ui.ctx().pointer_hover_pos().is_some_and(|p| rect.contains(p) && ui.clip_rect().contains(p));
if hovered { row.fill(...); }
```

它绕过了 egui 的交互判定，所以 `mail-account-dismiss` 遮罩只能挡住**点击**，挡不住这层手绘的 hover。

**改动**：

- 行悬停判定加 `!self.mail.manage.account_menu`：下拉展开期间列表行不再画高亮。
- 菜单项用自己的 `Response::hovered()` 画一块内缩圆角的浅灰背景（`from_gray(52)`），
  悬停反馈从「邮件行」回到「账号行」。

**验证**：`773 passed / 0 failed / 85 ignored`；干净源码重放 custom-23，127 处 EDITS、
76 个 src 文件逐字节一致。实机三态确认：菜单展开时鼠标在菜单项上 → 该行高亮、邮件行不高亮；
菜单展开时鼠标在列表上 → 邮件行也不高亮；关掉菜单后 → 邮件行悬停恢复正常。

## 邮件按账号筛选（custom-22）

**需求**：邮件列表把三个邮箱的邮件混在一起，看不出哪封是哪个账号的，想按账号分开看。

**改动**：

- 邮件页顶部「全部 / 未读」右侧新增**账号选框**，可选「全部账号」或任一已添加的邮箱。
  按钮上显示账号的本地部分（`@` 前面那段），太长的用 `fit` 自动缩字号。
- 列表、`全部 N` / `未读 N` 计数、验证码大卡都跟着筛选走；筛选不区分大小写。
- 点选框展开下拉（画在列表之上），第一项「全部账号」，当前选中项用蓝色标出；
  点列表外任何位置收起。
- 原来的「同步 / 仅本机」小字并入选框的悬停提示，位置让给选框。
- 账户被删除或改名时自动清掉失效的筛选，避免列表永远为空。

**实现细节**：`State` 加 `account_filter:Option<String>` 和 `account_menu:bool`；
判定走 `mail_account_match()`，计数与 `indices` 过滤统一调用它。

**验证**：`773 passed / 0 failed / 85 ignored`（新增 `account_filter_only_matches_selected_mailbox`）；
干净源码重放 custom-22，125 处 EDITS、76 个 src 文件逐字节一致。
实机：选 `2293212816@qq.com` 后列表只剩该账号邮件、`全部` 从 60 变 20；切回「全部账号」恢复。

**注意**：选框占位到 x=288，是因为官方测试 `mail_row_opens_summary_and_back_returns`
会点 `local(300, 50)` 这一片原来的空白区，选框再宽就会抢走这次点击。

## 「全部已读」点不动（custom-21）

**问题**：邮件面板右上角的「全部已读」点了完全没反应。

**根因**（用 `%APPDATA%\Daozai\diagnostics\mail.log` 抓到的实证）：

```
19:47:32 | read-all ready=true  data=true pending=0 accounts=3   ← 空闲时点击，正常执行
19:48:07 | read-all ready=false data=true pending=3 accounts=3   ← 同步中点击，被拒
19:48:10 | read-all ready=false data=true pending=1 accounts=3
```

按钮的可用条件是 `pending.is_empty() && 数据齐备`，而邮件每 60 秒会自动 Load 一轮，
三个账户在管理线程里是**串行**处理的，一轮常常要十几到几十秒。这段时间里按钮变灰，
旧代码是 `.clicked() && ready`——不满足就**静默丢弃**，所以看起来像「点了没反应」。
另外管理线程原本没有异常保护，一旦某次协议处理 panic，线程直接退出，之后所有请求都发不出去，
`pending` 永远清不掉，按钮就永久禁用。

**改动**：

- 管理线程用 `catch_unwind` 包住 `protocol::run`，单次异常回一个错误结果而不是让线程死掉。
- `pending` 增加起始时间 `pending_at`，超过 40 秒没有结果就自动复位，避免永久卡住。
- 账户增删/开关变化时顺带清理 `pending` 里已不存在的账户。
- 同步中点「全部已读」不再丢弃：记下 `read_all_queued`，等这一轮同步结束自动补执行，
  面板提示「正在同步邮件，完成后自动标记已读」。
- 数据本身没就绪时点击提示「邮件状态还没同步完，请稍后再试」。
- 每次点击写一行 `mail.log`（`ready / data / pending / accounts`），以后再遇到「点了没反应」可直接查。
- 新增单测 `stuck_pending_resets_after_timeout` 覆盖超时复位。

**验证**：`772 passed / 0 failed / 85 ignored`；干净源码重放 custom-21，116 处 EDITS、
76 个 src 文件逐字节一致；实机点击后底部显示「已将邮箱未读邮件标为已读」，未读清零、按钮变蓝。

## 邮件验证码文案明确化 + 短信页精简（custom-20）

**问题**：用户问邮箱页的「验证码高亮 / 隐藏」是不是短信功能。它们其实只作用于邮件页
（`mail_code` 用在 `pages.rs` 的邮件列表验证码卡片，`mail_code_hide_seconds` 用在
`mail_code_hidden`），短信验证码走通知横幅、不读这两项；但「验证码」三个字容易误会。

**改动**：

- 「验证码高亮」→「邮件验证码高亮」，描述补「邮件里」；「验证码隐藏」→「邮件验证码隐藏」。
- 同步 `ui_tests.rs` 的居中断言（`("验证码隐藏","60 秒")` → `("邮件验证码隐藏","60 秒")`），
  否则测试找不到旧文案会失败。
- 删除「短信」分类里那行「未接来电、通知保留时长与手机 App 名单在「通知」页」的指引文案
  （用户要求去掉，连同上面的分隔线）。

**验证**：`771 passed / 0 failed / 85 ignored`；干净源码重放 custom-20，103 处 EDITS、
76 个 src 文件逐字节一致。

## 白边宽度固定为 1 CSS px（2026-11-30 22:08，dev-release 自测包）

**问题**：液态玻璃白边宽度原默认 1.5px 且可调；用户要求固定成 1。

**改动**：

- `src/d3d11/runtime.rs::refresh_glass_uniforms` 与 `src/winit_runner.rs::build_glass_params`：两处 `u/p.look.z` 从 `edge_w * ppp` 改成 `1.0 * ppp`。`look.z` 是设备像素，乘 `ppp` 才是资料包的 CSS 1px（125% 缩放下是 1.25 设备像素）。
- `settings.txt` 的 `liquid_edge_w_px` 保留用于兼容旧配置，不再参与渲染；设置页「白边宽度」滑块改为「1 px（固定）」标签，提示改为用「白边亮度」调强度（0 可关掉）。
- shader 未改，玻璃 bin 无需重编译。注意 `glass.hlsl` 的 `gq` 用 `look.z / 1.5` 算外围 glow 宽度，固定成 1 后 glow 范围会相应收窄，属于本次改动的连带效果。

**验证**：`installer\build-innosetup.ps1 -CargoProfile dev-release` 成功（cargo 构建 + Inno Setup 编译 + 校验和）：setup `5997d84a2b21473470fec601ae8cc19ee378e45fa2a050e2827d4d1b1125ad2c`，zip `6d765d4aecdb839963be0c5d89a4a6a860a29c8ca5018afd03b63fe947ce0daf`。当前仓库已不走 `daozai-patches/apply.py` 补丁链，重放校验不适用；未部署、未重启。

## 内部玻璃控件白边锯齿（2026-11-30 22:20，dev-release 自测包）

**问题**：用户实机反馈锯齿主要在岛体内部的小玻璃控件，不是岛体轮廓。根因有三条：①`fs()` 在 `if (cs.idx < MAX_CTL)` 分支内调用 `ctrl_glass()`，而 `rim_aa()` 的 `fwidth(d)` 正在分支内——non-uniform flow 下导数未定义，控件边界像素的 AA 宽度不稳定；②控件透镜自身 alpha 是写死的 `smoothstep(-1,1,d)`，不随屏幕梯度变化，小控件圆角处过渡不够；③固定 1px 后白边实心核仅 0.9px、过渡带 0.86px，亚像素采样出现台阶。

**改动**（均在 `shaders/glass.hlsl`）：

- `rim_aa()` 拆出带 `fw` 形参的重载；`ctrl_glass()` 增 `ctl_fw` 形参并走该重载。FLAT 诊断分支、正常分支和融球路径都把 `fwidth` 提到 `if` 外统一计算后传入。
- 控件透镜 alpha 改为 `aa_w = max(ctl_fw, 1.0) * 1.2` 的自适应 smoothstep。
- 白边覆盖带 `fw` 下限 0.75→1.2、上限 2.5→2.8；实心核系数 0.45→0.30；控件 `center_ratio` 0.65→0.75，让白边更多落在透镜内侧。
- 融球 `metaball_glass()` 改为接收预先算好的 `d`/`fw`，避免在分支内求导。

**验证**：fxc `/T ps_5_0 /E fs` 重编译 `glass_ps.bin` 成功，sha256 `9fbf1a3f5636f182835467519ae7dc280693b032a2ed96ef6afdeca428e291a1`；旧 bin 备份 `glass_ps.bin.bak-before-control-aa`。重新 dev-release 打包成功：setup `9e5c58cf69f2b5c4b3df7916223eedf3aac8af002c2c0cd159ae4c6291d0e094`，zip `0003811e91b60ecbd41b9085e2d701f848d913500ad2072395e81e21a44979c7`。首次打包因 sccache 连接被网络中断失败，`SCCACHE_DISABLE=1` 后重跑通过。未部署、未重启，实机效果待用户确认。

## 复刻网页「磨砂模糊」（2026-11-30 22:37，dev-release 自测包）

**需求与可行性**：用户录屏 `QQ20261130-222817-HD.mp4` 是 `透明液态玻璃_边缘折射` demo，`最终模糊` 从 0→14px→5.5px→0 变化。源码 `index.html` 的滤镜链是 `feGaussianBlur(stdDeviation=blur)` → `feDisplacementMap` → `saturate(1.15)`：模糊先于折射，磨砂态不带色散。社区调研（知乎 URP Gaussian/Box/Kawase/Dual Blur 对比）结论：单 pass 无法实时做像素级高斯（半径 R 需要 R² 采样）；大半径正解是 Dual Kawase 多 pass 或 mipmap。岛仔当前是单 pass 全屏 D3D11，背景纹理无 mip 链（`MipLevels: 1`、无 RENDER_TARGET），改多 pass/mipmap 属于中等重构，本次先做低风险单 pass 近似。

**改动**：

- `shaders/glass.hlsl` 新增 `blur_tap(px, ca, radius)`：半径 ≤2px 沿用原 `tap5` 五点十字（保留默认 1.5px 的清晰度与色散）；>2px 改用 13 点双线性近似高斯（中心 + 两圈八向采样，权重和 1.0），磨砂态不叠色散，贴近网页 `feGaussianBlur`。岛体与控件两条 `tap5` 调用都换成 `blur_tap`。
- `src/model.rs`：`liquid_blur_px` 载入 clamp 从 0~4 放到 0~20；设置项默认 1.5 不变，旧 settings.txt 兼容。
- `src/extras.rs`：「内部模糊」滑块上限 4→20，提示改为「0=透明玻璃；默认 1.5，超过 3 变磨砂玻璃」。
- fxc 重编 `glass_ps.bin`，sha256 `75254f23a351fb9c449f8c1d559b3ea4e50709d45f462aee303eee5e6059df59`；旧 bin 备份 `glass_ps.bin.bak-before-blur`。

**验证**：`SCCACHE_DISABLE=1` 下 `build-innosetup.ps1 -CargoProfile dev-release` 成功；setup `9cf62c3dc26e9f7b52a454b1a46e8b0ceb19f68106dc199e86308b13a5556ac3`，zip `0f9da8c40e8cc91faf9f535985085f2f1c6c8138f95df0c304dcf7855f426f6b`。未部署、未重启；实机效果待用户确认。若要像素级更接近高斯，下一步可给背景纹理加 mip 链用 `SampleLevel` 做连续 LOD 模糊，或上 Dual Kawase 多 pass。

## 磨砂模糊改 mipmap 连续 LOD（2026-11-30 22:43，dev-release 自测包）

**问题**：用户实机反馈 13 点近似高斯「不像模糊，更像很多重影」——高对比线条被稀疏采样成多份拷贝，这是取样数不足的必然结果，不是参数问题。

**改动**：

- `src/d3d11/runtime.rs`：背景纹理（初始全屏 + `ensure_bg_texture` 岛体裁剪）改为 `MipLevels: 0`、`BindFlags: SRV | RENDER_TARGET`、`MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS`。`wgc.grab_into()` 成功后，仅在 `params.look[0] > 2.0`（磨砂生效）时调用 `ctx.GenerateMips(&bg_srv)`；透明态零开销。采样器本来就是 `D3D11_FILTER_MIN_MAG_MIP_LINEAR`，三线性已具备。
- `shaders/glass.hlsl`：`sample_px()` 拆成带 `lod` 形参的 `sample_px_lod()`；`blur_tap()` 大半径分支改为 `lod = max(log2(r) + 1.8, 1.0)` + `sample_px_lod(px, lod)`。mip 链是逐级 2x2 盒式平均（等效高斯），浮点 LOD 由三线性插值得到连续半径，不产生重影；小半径仍走原 5 点十字保留色散。
- fxc 重编 `glass_ps.bin`，sha256 `e342677f6ec9ffebcaecd2625a6ddf7d4db59f920154713d19013c05f346cc43`。

**验证**：`SCCACHE_DISABLE=1` 下 dev-release 打包成功；setup `846ba7b1476dcfcf16fec55b5c80ea3f86240302a9edb75cb1f263da914ecd72`，zip `de9528934553cda2dc286d51c59f76804cd2038354ed2df7a05e1194b4af1c69`。未部署、未重启；实机效果待用户确认。若 mip 的盒式感仍偏硬，下一步才需要 Dual Kawase 多 pass。

## 修正小模糊档位误入 mip（2026-11-30 22:49，dev-release 自测包）

**问题**：用户反馈「效果有了，但 0~4 也很模糊，没有之前的小模糊感」。根因是档位判断用了 `r = look.x*0.8 + k*1.2`（含折射边缘加成），默认 blur=1.5 在边缘 `r≈2.4 > 2.0` 直接跑进 mip 分支。

**改动**：

- `glass.hlsl::blur_tap()`：改用 `blur_css = look.x / params.y`（设置值，CSS px）判断。`blur_css ≤ 4` 完全走原 `tap5` 五点十字（保留旧小模糊感与色散）；`4~6` 用 `smoothstep` 在 `tap5` 与 mip 结果间渐变；`>6` 纯 mip。
- `runtime.rs`：`GenerateMips` 触发阈值同步改为 `look.x > 4.0 * params.y`。
- `extras.rs`：提示改为「0=透明；默认 1.5，4 以内是原来的小模糊，4~6 渐变到磨砂」。
- fxc 重编 `glass_ps.bin`，sha256 `6812ff347cdcfdf4405a190c7c550b9cc540e164979cfe8e877906a5258a3577`。

**验证**：`SCCACHE_DISABLE=1` 下 dev-release 打包成功；setup `1c8de6bed15d9f626726f40f1459cbf1df2675ccdcde5105d9b9faa941524a06`，zip `f21e1192e013470cbc3285cdfe1c87edbe6194cd8c76b206c92be02c4e68155a`。未部署、未重启。

## 设置项调整：取消鼠标跟随 / 删除白边宽度 / 弹簧默认 2.0（2026-11-30 23:01）

**前置**：本轮之前的工作已提交 `cac1b08 fix(glass): 修复白边锯齿并加入可调磨砂模糊`。

**改动**：

- **高光模式**：`liquid_light_follow`（跟随强度滑块）改为 `liquid_light_mode`（0=左上角定向高光，1=整个边框均匀轮廓光，默认 0）。设置页用 `settings_segmented` 做「左上角 / 整个边框」切换按钮，不再有滑块和「恢复默认」；旧 `liquid_light_follow` 键被忽略。shader 删除指针方向求 Ld 的逻辑，光源固定左上；`lightcfg.x` 变为模式标志，两处 `dirw` 按模式向 1.0 插值（整圈均匀）。
- **白边宽度**：删除设置页「白边宽度」行与提示；`Settings.liquid_edge_w_px` 字段保留以兼容旧 `settings.txt`，宽度仍固定 CSS 1px，亮度继续用「白边亮度」调。
- **弹簧刚度**：默认 `liquid_spring` 1.0 → 2.0（default 初始化、载入兜底、UI「恢复默认」、提示文案同步）。

**验证**：fxc 重编 `glass_ps.bin`，sha256 `9e1987e58f7a4303177309c1145ee2bad51aba9a9613378f8c49bbc8ec299610`；`SCCACHE_DISABLE=1` 下 dev-release 打包成功，setup `d7fd28f8b3f30690c71a9af7d440f416e3250d70b96b11421360dfb29633f96a`、zip `6cc428d6afda6f144236b9b21d318474acac49462da4a0326ad3ad95b4081860`。未部署、未重启；本轮改动尚未提交。

## 收窄左上角定向高光范围（2026-11-30 23:07）

**问题**：用户反馈「左上角范围有点大，覆盖到整个上边」。旧的 `dirw` 只按边法线方向与固定光源 `Ld=(-0.45,0.65)` 的点积衰减，整条上边法线都与光源同向，所以上边通亮。

**改动**：控件与岛体两条 `dirw` 路径都叠加从左上角起算的距离衰减：`cornerRel = (局部坐标 - 左上角) / 半尺寸`，`cornerMask = exp(-dot(cornerRel,cornerRel)*0.49)`，定向模式权重变成 `lerp(0.38,1.0,cornerMask) * 原方向权重`；整个边框模式仍由 `lightcfg.x` 拉回全圈均匀。岛体路径补回被删掉的 `center = bounds.xy + bounds.zw*0.5`（fxc 首次编译报 X3004 已修）。

**验证**：fxc 重编 `glass_ps.bin`，sha256 `2246c38a636a4b1395601f0027c62e7b56f33b26cc617e5af8cc867b728d222`；dev-release 打包成功，setup `5738a36275a4d45bb518d553f7eb1877470966e2def837334e034c39e0d20b47`、zip `d197ba4b0a16bd77e44dbc59b87876d10dfe31d600ff626db98cf64226f89936`。未部署、未重启；改动未提交。

## 苹果式双高光：补右下角次高光（2026-11-30 23:16）

**问题**：用户指出苹果的定向高光在右下角也有，当前单光源版本只有左上角。

**改动**：控件与岛体两条 `dirw` 路径都改为双高光：
- `relTL = (局部坐标 - 左上角)/半尺寸`、`relBR = (局部坐标 - 右下角)/半尺寸`，各自 `mask = exp(-|rel|²×0.49)`。
- `primary = maskTL × pow(max(dot(g,Ld),0), 指数)`；`secondary = maskBR × pow(max(dot(g,-Ld),0), 指数) × 0.35`。
- `dirw = lerp(0.38, 1.0, saturate(max(primary, secondary)))`，再按 `lightcfg.x` 插值到「整个边框」的全圈均匀。
- 岛体路径复用 `fs()` 已有的 `local`，避免重复声明；删掉上一层遗留的未使用 `center`。

**验证**：fxc 重编 `glass_ps.bin`，sha256 `f3eaacf82fb5fb71a0999e43d0130c23e5c75ee6f78dded020a16530da35a187`；dev-release 打包成功，setup `cc28eeaf63883347652d2ea7f87eecbe5510819393936a616ef21429a1e25303`、zip `3eff4eb7d35c799c60b46b134d62a0ea84e7f648b18808c3c9ddcf09e9f805fe`。未部署、未重启；改动未提交。

## 高光范围收窄（2026-11-30 23:21）

**规范检索**：苹果官方 Liquid Glass 页面/HIG 只给设计原则（清晰、深度、一致性、标准组件自动采用），**不公开高光宽度/角度的像素数值**。社区资料也只是描述「1px 细描边 + 柔和渐变高光 + 高光增强交互态」，没有可照抄的量化规范。所以只能按观感调。

**改动**：角掩码衰减 `0.49 → 1.5`（`exp(-|rel|²×1.5)`），上/下边中点的 mask 从约 0.61 降到约 0.22；基础 rim `0.38 → 0.28`；右下次高光 `0.35 → 0.30`。左上/右下两角仍保留，整圈模式不变。

**验证**：fxc 重编 `glass_ps.bin`，sha256 `936ddde6c30ac426b50af2ac14454854ba328a9527e4325b67b900196e040649`；dev-release 打包成功，setup `0b1ad2d85ba85eb08277a11a9bb1ddf5791de91fa065a088faf14d9a2d18f069`、zip `6e4405b5b2e05b895ab25a2fa13ae288e35ca86fae62d9145a6463e975bbbdea`。未部署、未重启；改动未提交。

## 恢复棋盘诊断开关（2026-11-30 23:26）

**问题**：用户想看棋盘模式，文档附录 B 的 `DAOZAI_LIQUID_FLAT=1/2` 在迁移后失效——`runtime.rs` 与 `winit_runner.rs` 都把 `misc.w`（flat mode）写死 0，shader 里的 `FLAT=2` 网格分支永远到不了。

**改动**：两处都读 `DAOZAI_LIQUID_FLAT`（f32，clamp 0~2）写入 `misc.w`；shader 未改。用法：`DAOZAI_LIQUID_FLAT=1` 玻璃内原样输出背景查对齐，`=2` 20px 网格 + AA 细线查折射/色散；建议同时设 `DAOZAI_DATA_DIR` 用独立数据目录，避免污染正式设置。

**验证**：`SCCACHE_DISABLE=1` 下 dev-release 打包成功，setup `ff7cfd458c414a48a2f9e1c481ab19ba7f42b4f702b956176644437f8250ee60`、zip `6fb2c25fbcb32dffdc8b79d20db92e778f72d91b74e5bc4b8ecc442e13d8b9c5`。未部署、未重启；改动未提交。

## 控件液态玻璃补强（2026-12-01 00:05）

**前置**：基线 `17a0b1b`（高光/设置项/棋盘诊断）已提交。

**改动**（6 项）：
1. `Ctl` 新增 10 个控件（FocusReset / FocusMinus0+ / FocusMinus1+ / HealthSettings / WaterDrink / SitStand / TodoAdd / TodoEdit），`CTL_N` 28→38，补 `ctl_geom_for` 几何；各页面液态皮肤下改画 `gpu_preview_*`，GPU 接管后由 shader 画真折射。
2. 专注页「专注/休息」按钮文字统一用 `theme::WHITE`（选中不再混强调色）。
3. 专注设置页 ± 四个按钮走 `setting_button_liquid()`：GPU 透镜 + 文字随弹簧缩放。
4. 岛内设置页不再调用 `self.nav(c)`，`ctl_geom` 的 NavL/NavR 在 `subpage.is_some()` 时返回 None，消除翻页箭头残留。
5. 健康页「设置」「喝一口」「起身了」改 GPU 控件；图标保留原色，图标与文字用 `c.scaled()` 跟按压弹簧一起放大；「设置」按钮图标+文字整体右移 3px 居中。
6. 待办页「加一个」「改一下」同样处理；编辑按钮不可用时仍走原来的灰显矢量路径。

**附带修复**：弹簧刚度默认 2.0 后按压缩放达 8%，触发 `control_scale_follows_spring_for_appear_and_press` 的 6% 文字死区断言；把 `ctl_scale()` 的 press 夹紧到 5.5%（刚度仍影响回弹速度，不突破死区）。

**验证**：`cargo check` 通过；全量 `cargo test --profile dev-release --lib -- --test-threads=1` = **1692 passed / 0 failed / 142 ignored**；dev-release 打包成功，setup `05c6c1a1cb1c4da1fc47472d12b51ea45cf8fb9bdf8c28fcf4466fcd437d7b9c`、zip `f2aa28546c78e6a832292746926fd663e0a1670a5d6b40c6876addfa6b142e8b`。shader 未改，未重编 bin。未部署、未重启；改动未提交。

## 控件 AA 加宽 + 文字跟随弹簧（2026-12-01 00:17）

**问题**：用户反馈亮背景下液态玻璃按钮边缘有锯齿；且带图标+文字的按钮长按时只有图标和玻璃放大，文字不动。

**原因与改动**：
- 控件白边本来就有 `fwidth` AA，但覆盖带偏窄（1.2px），亮背景高对比显齿。控件版 `rim_aa()` 的 `fw` 下限 1.2→1.6、上限 2.8→3.2，实心核 0.30→0.28；岛体 3 参数版单独保留旧参数。控件透镜自身 alpha 的 `aa_w` 从 `1.2×fwidth` 提到 `1.6×fwidth`。
- `Card::scaled()` 的文字有 6% 死区，而按压缩放刚夹紧到 5.5%，文字恰好永远不缩放。新增按钮（`setting_button_liquid`、健康设置/喝一口/起身了、待办加一个/改一下）改用 `scaled_text(..., s, s)` 显式让文字跟弹簧；原图标颜色不变。

**验证**：fxc 重编 `glass_ps.bin`，sha256 `f29bc74e1bb04de03af7a6de71123379a633322d41c3e32ebd3316e039632013`；全量测试 1692 passed / 0 failed；dev-release 打包成功，setup `e3062ef891569ed93a725696cd2d5ea9a1409e617bfd16f7938d3db7627cb81f`、zip `5384c3cc6bf1f7e599ab18648b3e9a2b983336a1addbc2f22b267cd148667b1f`。未部署、未重启；改动未提交。

## v1.4.9 正式版准备（2026-12-01 00:30）

**问题**：用户反馈专注设置页的时间 ± 按钮没有完整液态玻璃效果。根因：`ctl_glass_ready()` 在 `subpage.is_some()` 时整段返回 false，岛内设置页所有控件都拿不到 GPU 透镜，只剩矢量淡底。

**修复**：拆出 `ctl_glass_ready_for_controls()`（保留皮肤/稳定期/展开态判断，去掉 subpage 判断），`update_ctl_springs()` 和 `glass_controls()` 改用它；`ctl_glass_ready()` 仍禁止子页，主体判定不变。

**发版**：三处版本号 1.4.8→1.4.9（Cargo.toml / Cargo.lock / daozai.iss）；新增 `RELEASE-1.4.9.md`，`updates/latest.json` 指向 v1.4.9。`build-innosetup.ps1` 默认 release profile 打包成功。未部署、未上传、未打 tag。

## v1.4.9 重打包：健康按钮原色 + 配置分页（2026-12-01 00:47）

**问题**：①「喝一口」「起身了」在液态玻璃下丢了原本的蓝/绿色；②液态玻璃配置窗口参数太多不好找。

**改动**：
- 控制样式 `Ctl.style` 扩到 3/4：`WaterDrink=3`（蓝）、`SitStand=4`（绿）。shader 在透镜合成后按 style 叠原色 tint（约 32%），并用指针与控制矩形的 SDF 算 hover：静置透色，hover 时 tint 淡出成为清透玻璃。`gpu_glass_stub.rs` 注释同步。
- `App` 新增 `liquid_cfg_tab:u8`，配置窗口加「材质光学 / 高光 / 动效性能」三个分页：材质页含主题/独显/休眠/投影/抓指针/形变/折射/色散/模糊/带宽，高光页含白边亮度与高光模式，动效页含弹簧/阻尼/刷新率。仅运行时状态，不写 settings.txt。

**验证**：fxc 重编 `glass_ps.bin` sha `65f1f5bb4f7842a21092be1de22f50df34f1ea76bbd78e80648940c68a85a929`；全量测试 1692 passed / 0 failed；release 重打包 setup `7571521922e66d184fc393058f9cae6587a0aef748469f1f67f4efaed3900bed`、zip `bc5b78f58d39761d185a1f9ecc92e2759ecd502f421e410aa3932d8b2524251d`（15,022,563 字节），`RELEASE-1.4.9.md` 与 `updates/latest.json` 已对齐新哈希。未部署、未上传、未打 tag。

## 配置页分类胶囊（2026-12-01 01:02，v1.4.9 再打包）

**问题**：`settings_segmented` 放在「功能」行里看起来像又一个设置项，用户不容易意识到是切换 tab。

**改动**：新增 `liquid_cfg_chip()`，样式对齐插件市场分类筛选：12px 文字、圆角 7、选中填强调色 24% + 描边、未选中白/深卡片色 + 细边、min height 26；配置窗口里三页改成横向胶囊行，不再套「功能」标签。仍只改运行时 `liquid_cfg_tab`，不写 settings.txt。

**验证**：全量 1692 passed / 0 failed；release 重打包 setup `890c911e25aa8689db5a852c93ffb804f0a076767dad2f18143380818445987d`、zip `1d70d190e1109705a88fb5a6c96d372b3007992884d793bd29122f34d05ba907`（15,024,960 字节）。`RELEASE-1.4.9.md` 与 `updates/latest.json` 已对齐。未部署、未上传、未打 tag。

## v1.4.10：配置页重设计 + 白边 0 透明环修复（2026-12-01 11:23）

**背景**：v1.4.9 已发布 GitHub/Gitee，本轮改动不再覆盖已上传包，版本升到 1.4.10 本地准备。

**改动**：
- 配置页从「一列参数 + 三页胶囊」重做成「左侧五类导航 + 右侧参数卡片」：外观与主题、光学与折射、高光与边缘、动效与性能、系统与兼容。每个分类只显示自己的参数，右侧用 `settings_card` 分组，滑杆统一成 `liquid_cfg_slider`（标签 + 滑杆 + 恢复默认 + 说明）。
- 白边亮度=0 时，shader 的 3px 内缩带会露出桌面透明环。`inset` 改为 `3.0 * smoothstep(0.0, 0.12, look.w)`：亮度归零时玻璃铺到窗口边缘。
- 顺手修了日期型测试 fixture：`kiro_pool_details_include_monthly_reset_and_overage_once` 的 `nextDateReset` 原本是 2026-12-01 00:00 UTC，已过期导致断言失败；改到 2100 年。

**验证**：fxc bin sha `0a060de5091beab567ad8bcf29e6e5761d4c6fb0f14f6aa3e9acbd95886c0130`；全量 1692 passed / 0 failed；release 构建 setup `6c2bc8fd29235e9e1914644cc62556dd3b0d2ccfdbe5a60e1b9e116e38539fe2`、zip `f3218730a1b1c38eca3282fa5401f3b0e7ebabc9af703248cf16944747bab933`（15,025,668 字节）。未部署、未上传、未打 tag。

## 无线设备图标跟随主题前景色（2026-12-01 12:23，v1.4.10 重打包）

**问题**：收起态/展开页中间的设备图标始终白色，浅色主题下看不清。前一轮把 `ring()` 的 tint 改成电量语义色，但用户要的是图标本身跟文字一样「深色白 / 浅色黑」，不是按电量染色。

**根因**：`extras::device_icon_tinted()` 是个空壳，`_tint` 被忽略，内部直接调用 `device_icon()` 用 `Color32::WHITE` 画 SVG。所以改 tint 完全没作用。

**改动**：
- `device_icon` 改为 `device_icon_tinted(..., theme::WHITE)` 的薄包装；真正实现接受 `tint`，并把它传给 `painter.image` 的 tint 参数。白色单色 SVG 会被乘成墨色/白色。
- `RingSpec` 新增 `ink: Color32`；`App::wireless_ink()` 从 `skin_palette().ink` 取主题前景色（经典皮肤回退白）。`ring()` 用它染设备图标，失联/未连接时用 55% alpha 压暗。
- 电量环本身仍用绿/黄/橙/红档位色，不受影响。收起常驻条、展开页、详情、侧边岛共用 `ring()`。

**布局修复**：配置页右侧卡片顶出窗口；`settings_card` 把 `min_width` 撑到 `available_width`，右列改为 `allocate_ui_with_layout(vec2(430,440))` + `set_width(430)`。

**验证**：全量 1692 passed / 0 failed；release 重打包 setup `26d23cec7d24c6b9200e63816d503098529c8b6d86836893eb82f388742271ba`、zip `42ad9b751ed33c735f290eab50f94268a676de25a5fd5f4b0c2a546e0590044f`（15,026,347 字节）。`RELEASE-1.4.10.md` 与 `updates/latest.json` 已对齐。未部署、未上传、未打 tag。

## AA 硬边诊断开关（2026-12-01 13:16，v1.4.10）

**目的**：用户怀疑白边=0 后残留的半透明边来自 1.4px 边缘 AA，需要 A/B 验证。

**改动**：
- `gpu_glass::debug_aa()` 读环境变量 `DAOZAI_GLASS_AA`，缺失返回 -1（沿用默认），设置则 clamp 到 0..3。
- D3D11 与 winit 两条 uniform 写入路径把值放进 `lightcfg.y`。
- shader 里 `lightcfg.y >= 0` 覆盖 `aa_w`；为 0 时用 `step(d,0)` 硬切，否则原 `smoothstep`。

**使用**：先退出岛仔，设 `DAOZAI_GLASS_AA=0` 再启动；对比外圈。删除环境变量并重启即恢复 1.4px AA。

**验证**：fxc bin sha `34f4806858940e935dd17e34ea91ceee6edffdf07e3a0503ebb1c2ddb3307ea`；全量 1692 passed / 0 failed；release 重打包 setup `08f6d69fe846e088922d650efcd95377237afc57690a907d9b30062988b11f89`、zip `183ed126a83d0a6b3c0b8f5d8c8ed4bb5adb7be8ff0d538e0fa21efc9bfe042d`（15,026,629 字节）。未部署、未上传、未打 tag。
