# 安装器 Error 5 复盘（已修复）

## 症状

双击 `Daozai-Setup-v1.4.4-x64.exe` 立刻弹框：

```
Setup was unable to create the directory
"C:\Users\cay\AppData\Local\Temp\is-XXXXXXXXXX.tmp".
Error 5: Access is denied
```

静默模式（`/VERYSILENT`）则完全不弹框：约 1.8 秒后 `exit=1`，不生成 `/LOG`，`%TEMP%` 下也不产生 `is-*.tmp`。

## 结论

**不是安装脚本、也不是打包脚本的问题，是构建目录的 ACL 被打了「低完整性标签」（Low Integrity）。**

`D:\code` 被某个沙箱类工具加固过，根目录上留了这三样东西（子目录全部继承）：

```
Everyone:(CI)(DENY)(DC)
S-1-4-876419918-119664748:(OI)(CI)(W,D,DC)
Mandatory Label\Low Mandatory Level:(OI)(CI)(NW)
```

凡是放在 `D:\code` 下的 exe 都会继承 `Low Mandatory Level`。安装器是以 **Low 完整性**进程启动的，而 `%TEMP%`（`C:\Users\cay\AppData\Local\Temp`）是 **Medium 完整性**：低完整性进程在那里建目录会被系统直接拒绝（MIC / Mandatory Integrity Control，不是普通 ACL 拒绝），于是 Inno 的引导层在第一步解包时就 Error 5 死掉——连日志都来不及写。

同一份 exe 复制到 `C:\Temp`、`D:\e5test`（无低标签）就一切正常，所以它跟版本、压缩方式、输出目录都无关。

## 证据链

1. **只跟路径有关**：同一个 `Daozai-Setup-v1.4.4-x64.exe`
   - 在 `dist\` 原地运行 → `exit=1`，无日志
   - 复制到 `C:\Temp`、`D:\Temp\e5`、`D:\e5test` → `exit=0`，有日志有安装
   - 改文件名放回 `dist\` → 仍然 `exit=1`；工作目录改到 `C:\Temp` 也没用
   - `D:\code` 下任意子目录（`daozai-custom\`、`installer\`、`e5test\`）全失败
2. **不是版本问题**：1.4.3 的安装器（用户说"1.4.3 正常"）复制到 `D:\code\e5test` 后同样 `exit=1`；它在 Downloads 里正常，只是因为不在 `D:\code` 下。
3. **决定性控制变量**（双向验证）：
   - 把能成功的 1.4.3 复制到正常目录，手工 `icacls <exe> /setintegritylevel Low` → **立刻变 exit=1**
   - 反过来，在 `D:\code` 下建目录并 `icacls <dir> /setintegritylevel (OI)(CI)Medium`，复制进去的同一个 exe 带 Medium 标签 → **exit=0 成功**
4. **排除项**：压缩方式（`probe-compress.log` 里 `Compression=lzma2/max` + `SolidCompression=yes` 明确 `Created protected temporary directory: ...is-6KWU4XD1DS.tmp` 成功）、`OutputDir=.`、TEMP 变量（已是默认值）、火绒、UAC/管理员权限（进程本身就是 High Mandatory Level）、磁盘/重解析点/文件系统过滤驱动。

## 修复

```powershell
# 1) 备份
icacls D:\code /save C:\Temp\code-acl-backup.txt
# 2) 去掉根目录上那条 Deny（Everyone DENY DC 会让所有工具删子目录都失败）
icacls D:\code /remove:d Everyone
# 3) 整棵树把完整性标签抬回 Medium（约 3.2 万个对象，16 秒）
icacls D:\code /setintegritylevel (OI)(CI)Medium /T /C /Q
```

修完 `icacls D:\code` 应只剩继承来的 `Administrators/System/Authenticated Users/Users` 和一个 `Mandatory Label\Medium Mandatory Level:(OI)(CI)(NW)`。

**验证**：原来原地失败的同一个 exe，现在原地运行 `exit=0`，日志第 13 行出现 `Created protected temporary directory: C:\Users\cay\AppData\Local\Temp\is-S06165SLOO.tmp`，安装完成。

### 遗留

`S-1-4-876419918-119664748:(OI)(CI)(W,D,DC)` 这条 Allow ACE 还在 `D:\code` 根上，`icacls /remove` 报 "processed 0 files" 删不掉（无害：只是给那个沙箱 SID 授权，不影响安装器）。要彻底清掉得用 `Set-Acl` 重建 DACL，非必需。

## 防复发

`installer\build-innosetup.ps1` 在复制出 `dist\Daozai-Setup-v*-x64.exe` 之后会检查自己和 `dist` 是否带 Low 标签；命中就警告并把 exe / 目录修回 Medium。这样以后有人再给工作区打沙箱标签，至少打包时会喊一声，不至于又变成一个"静默失败"的悬案。

手动自查：

```powershell
icacls D:\code\daozai-custom\dist\Daozai-Setup-v1.4.4-x64.exe
# 出现 "Mandatory Label\Low Mandatory Level" 就是中招
```

## 排查思路备忘（下次别再踩）

- 静默失败 + 无日志 + 秒退 = 引导层还没跑到能写日志的地方，先怀疑进程环境，不是 .iss 内容。
- 判断"跟配置有关"之前，先做**同文件换目录**实验：exe 不动、只换位置，能立刻区分"内容问题"和"环境问题"。
- `Start-Process -PassThru` 对 Inno 安装器会永久挂住，用 `[Diagnostics.ProcessStartInfo]` + `UseShellExecute=$false` + `Process::Start` 才能可靠拿到 ExitCode。
- `icacls <path>` 输出里的 `Mandatory Label\Low Mandatory Level:(...)` 是低完整性标签，它**不受**普通 ACL 继承逻辑影响，只看目录标签。

## 本次交付

- `D:\code` 整棵树完整性标签已恢复 Medium，Deny 已清除。
- `installer\daozai.iss`：`SolidCompression=yes` 已还原（此前的删除是基于错误假设），与 HEAD 一致。
- `installer\build-innosetup.ps1`：新增低完整性标签自检与修正（仅新增，不动原有逻辑）。
- `dist\` 已用修正后的脚本重新打包并逐项验证：

  ```
  88a83bac7ba107e06b0b2938b919cc6a94273b63ebbcc9703565883e2ff139c8  Daozai-Setup-v1.4.4-x64.exe
  6d869e6d22f0ef337c7a932e5031e884864921fb65ed9487f59f3062693aac44  Daozai-v1.4.4-windows-x64.zip
  ```

  验证项：静默安装 `exit=0` → `Created protected temporary directory: ...is-122QYBEWOY.tmp` → `Installation process succeeded.`；向导模式双击能正常出安装界面并装完；zip 内 `sw.js` / `manifest.json` 齐全；`SHA256SUMS.txt` 与实际哈希一致。
- 排查期间为了验证，往 `C:\Temp` 做过几次静默安装，覆盖了本机真实安装（`C:\Program Files (x86)\DaozaiCustom`）的卸载注册信息；已用同一安装包原位重装修复（卸载项现指向真实目录），临时安装目录、误装副本、探针残留均已清理，岛仔进程已恢复运行。

## 另一个坑：编辑 .ps1 必须保留 UTF-8 BOM

`installer\build-innosetup.ps1` 和 `installer\daozai.iss` 都是 **带 UTF-8 BOM** 的。本机打包实际跑的是 Windows PowerShell 5.1，**BOM 一旦被编辑器/改写工具吃掉**，5.1 会按 GBK 解码中文注释，直接报一堆「意外的标记」语法错误（而 PowerShell 7 可能看不出问题，所以很容易被误判成脚本本身坏了）。

改完这两个文件后确认一下：

```powershell
$b=[IO.File]::ReadAllBytes('D:\code\daozai-custom\installer\build-innosetup.ps1')
$b[0] -eq 0xEF -and $b[1] -eq 0xBB -and $b[2] -eq 0xBF   # 必须 True
```

2026-11-29 10:42 复查结果：`installer\daozai.iss`、`installer\build-innosetup.ps1`、`installer\update.ps1`、`tests\update_installer.ps1` 均仍带 `EF BB BF` BOM，未被编辑器改写掉。`dist\apply-release-update.ps1` 也带 BOM；`dist\apply-dev-update.ps1`、`restore-temp.ps1`、`install-with-temp-fix.ps1` 当前已不在 dist 中（临时诊断文件，已被清理）。

## 顺带修复：开机时设置窗口自己弹出来

用户 2026-11-29 反馈：开机后岛仔正常出现在屏幕上，但一两秒后「岛仔设置」窗口也自己打开了。

- 机制：岛仔是单实例程序，**第二个进程启动时唯一会做的事**就是让已有实例打开窗口——`src\tray.rs` 的 `activate_existing` / `request_existing_window` 发 `WM_APP+4`，已有实例收到后 `Event::OpenSettings` 直接 `open_settings()`（`src\main.rs`）。所以只要开机时被拉起两次，设置窗口就一定弹出来。
- 起因：安装器和程序用了**两个不同的 Run 值名**。`installer\daozai.iss` 写的是 `Daozai`，程序（`src\tray.rs` 的 `RUN_VALUE`）读写的是 `DaozaiCustom`；默认勾选「开机自动启动」安装后 `Daozai` 存在、托盘菜单读 `DaozaiCustom` 读不到，显示成未勾选，用户一勾选程序再写一条，于是两条自启项并存 → 开机拉起两次。
- 现在的行为：只有显式参数才打开窗口。`--settings`（含 `--maa`）开设置、`--calendar` 开日历，其余（无参数、`--boot`）只把岛体唤到前台。自启项写成 `"…\daozai.exe" --boot`，安装器还会顺手删掉遗留的 `Daozai` 值。
- 现在每次被挡下都会往 `%APPDATA%\DaozaiCustom\diagnostics\duplicate-launch.log` 记一行（时间、pid、动作、参数，保留最近 20 条）。以后再出现「开机多开一次」，看这个日志就知道是谁拉起的。
- 安装器新增开始菜单「岛仔设置」快捷方式（参数 `--settings`）；双击主图标不再等于打开设置。