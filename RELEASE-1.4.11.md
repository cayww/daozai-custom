# 岛仔 v1.4.11（2026-12-02）

本版本完整合入上游 v0.6.73，并把内置电量组件升级到与上游 Python 1.19.7 对齐的 Rust 版。

## 上游合入

完整合入上游 v0.6.73（121 提交）。上游功能更新见：  
<https://github.com/Renly1994/xiaotang-daozai/releases/tag/v0.6.73>

## 定制版改动

- **内置电量组件升级**：Rust 版对齐上游 Python 1.19.7，补齐 38 项无线设备协议——ROG 魔导士 / Delta II / Cetra、小米电竞鼠标 2 / 4 Pro、ATK N9 V2、HyperX Stinger Core、迈从 K7 Ultra / 1015、黑爵 AK980、GANSS GS3104T Pro、VGN 蜻蜓 3 系列、Dareu EK87 Pro 等。不复制 Python 的 report_proof 机制，按 VID/PID/usage/interface + 产品名 / 回包签名区分设备。
- **上游功能在定制版的适配**：歌词组合样式（适配定制 egui pin）、功耗显示与常驻指标按本机可用性过滤、开机启动三态（识别 Windows 已禁用）、插件集市上架提示（用「最近更新」替代发布时间排序）、Gitee 附件名大小写匹配。

## 下载

| 文件                               | SHA-256                                                            |
| -------------------------------- | ------------------------------------------------------------------ |
| `Daozai-Setup-v1.4.11-x64.exe`   | `2b918db1629408d0fec2f8231abf857b8cb3728db67bf8a4273b29671c6d1125` |
| `Daozai-v1.4.11-windows-x64.zip` | `60d61554c9aa7ca3359e78c492e0407b0c0b08b8c52c531e28387caa29a717e6` |
| `Daozai-BrowserExtension.zip`    | `26f60d4495200594055fb987afc7a56e0e14a3e0ddbe4dc7da4fa60ddb036b52` |

完整校验清单见 `SHA256SUMS.txt`。
