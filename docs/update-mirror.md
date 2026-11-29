# 岛仔定制版应用内更新镜像（Gitee）

正式版优先检查 GitHub（`cayww/daozai-custom`）。GitHub 检查或下载失败时，客户端自动切到 Gitee 镜像仓库 `ireinasuki/daozai-custom`：

- 清单：`https://gitee.com/ireinasuki/daozai-custom/raw/master/updates/latest.json`
- 发布包：`https://gitee.com/ireinasuki/daozai-custom/releases/download/vX.Y.Z/Daozai-vX.Y.Z-windows-x64.zip`

**仓库必须公开**：清单与 release 附件都要免登录可下载；私有仓库会导致镜像检查失败。

安全约束（已由代码强制）：

- 只允许 `raw.giteeusercontent.com` 的同路径签名跳转，以及本仓库 `gitee.com/ireinasuki/daozai-custom/attach_files/<数字>/download/<文件名>` → `foruda.gitee.com` 跳转。
- 镜像 ZIP 必须用与 GitHub 原始包**同一份 SHA-256**；客户端不会用镜像自己声明的哈希绕过校验。
- 版本必须严格 `vX.Y.Z`，且高于当前版本才会提示。

## 每次正式发布

1. 只打包一次，把同一份 `Daozai-vX.Y.Z-windows-x64.zip` 同时上传到 GitHub 和 Gitee 的 `vX.Y.Z` release 附件（含 `daozai.exe` / `daozai-halo.exe` / `daozai-bridge.exe` 三组件）。不要用 Git 自动生成的源码 ZIP。
2. 用未登录浏览器或命令行从 Gitee 附件下载 ZIP，确认免登录，并与 GitHub 原始 ZIP 核对大小与 SHA-256。
3. 生成清单：

   ```powershell
   powershell -NoProfile -File scripts/new-update-manifest.ps1 -Archive dist/Daozai-vX.Y.Z-windows-x64.zip -NotesFile release-notes.txt -OutputPath latest.json
   ```

   产物形如：

   ```json
   {"schema":1,"version":"v1.4.4","size":12374782,"sha256":"08eec4c9...","notes":"更新说明"}
   ```

4. 把 `latest.json` 提交到仓库 `master` 分支的 `updates/latest.json`。**确认附件已可下载后再更新清单**，不要提前发布、不要镜像测试版。
5. 在一台能访问 Gitee、不能访问 GitHub 的 Windows 上验证：检查更新 → Gitee 下载 → 安装 → 重启后版本正确、设置无丢失、三组件（含电量组件）均更新。

旧版没有 Gitee 更新逻辑，不会因为上传镜像包就自动识别。
