# 随安装包附带的网易云进度插件

岛仔「设置 → 自定义与集成 → 网易云音乐 → 启用精准进度」直接使用这里的文件，不联网下载。
文件原样取自上游发布，大小和 SHA256 与 `src/media_plugin.rs` 的清单一致，安装前会再次校验。
它们与岛仔只是放在同一个安装包里分发（mere aggregation），岛仔本身不链接这些代码。

| 文件 | 上游 | 版本 | 许可证 | 源代码 |
|---|---|---|---|---|
| `BetterNCMII.dll`（x64）、`BetterNCMII86.dll`（x86） | BetterNCM（现名 chromatic） | 1.3.4 | GPL-3.0 | https://github.com/std-microblock/chromatic/tree/1.3.4 |
| `InfLink-rs.plugin` | InfLink-rs | v3.4.0 | GPL-3.0 | https://github.com/apoint123/inflink-rs/tree/v3.4.0 |

许可证全文见 `LICENSE-GPL-3.0.txt`。

These files are shipped unmodified from the upstream releases above and are verified against the
pinned sizes and SHA-256 hashes before installation. They are distributed alongside Daozai
(mere aggregation); Daozai does not link them. Source code is available at the links above;
the full license text is in `LICENSE-GPL-3.0.txt`.
