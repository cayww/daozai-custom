# 岛仔 v1.4.12（2026-12-03）

本版本合入上游 v0.6.74，完成设置页对齐与界面英文化，升级 egui 0.38；更新检查改用直连 GitHub、失败回退 Gitee。

## 上游合入

完整合入上游 v0.6.74，上游功能更新见：  
<https://github.com/Renly1994/xiaotang-daozai/releases/tag/v0.6.74>

之前合并过程中发现的问题已在本版修复。

## 定制版改动

- **界面英文化**：设置侧栏、设置页与液态玻璃配置弹窗的文案全部接入 i18n。
- **网易云**：内置 InfLink-rs 精准进度插件的安装与管理；跳转优先走 SMTC，CDP 调试端口改为可选且默认关闭。
- **AI 对话**：Claude Code / Codex 会话状态与审批提醒，兼容 WorkBuddy / CodeBuddy / Kimi、DSH / Cursor / Hermes / Antigravity 只读会话；共享会话可在岛上处理部分单次命令/文件操作审批，范围授权与密文问题仍需回原会话，会话状态以胶囊常驻。
- **渲染与依赖**：egui 升级到 0.38，并清理随之冗余的代码；暂时屏蔽使用 D3D12 的材质插件。
- **更新检查**：移除第三方 GitHub 下载代理镜像，GitHub 慢或连不上时回退 Gitee，校验方式不变。

## 下载

| 文件                               | SHA-256                                                            |
| -------------------------------- | ------------------------------------------------------------------ |
| `Daozai-Setup-v1.4.12-x64.exe`   | `c2013c637fc7f6560247c860d056f607b82a308a4ff0723e27f8c7d1066040c9` |
| `Daozai-v1.4.12-windows-x64.zip` | `7dbf39e3f1ddf8c837997605609ad9acb2911b82e546cda569da1db3a810ef82` |
| `Daozai-BrowserExtension.zip`    | `26f60d4495200594055fb987afc7a56e0e14a3e0ddbe4dc7da4fa60ddb036b52` |

完整校验清单见 `SHA256SUMS.txt`。
