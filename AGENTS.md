# 分支与工作区

- 当前工作区：`D:\code\daozai-custom`，检出 `main`。
- 当前只有一个实际工作树；不要假设 `test/acceptance` 或其他固定工作树存在。
- 改动按用户要求直接在 `main` 处理；需要隔离时先向用户确认，不自行新建固定工作树。
- 发版时在 `main` 上改版本号、写 CHANGELOG 和发布说明、打标签。

# 对话工作方式

用户只说要做什么，分支、出包和部署由对话按本文件处理。

- 开工前确认当前仓库状态和 `main` 工作树是否干净；同一时间只由一个对话改 `main`。
- 改完先做相关的定向验证。正式发版必须跑全量测试；dev-release 自测包是否跑全量测试以用户要求为准。
- 打包只走 `installer\build-innosetup.ps1 -CargoProfile <release|dev-release>`。是否部署、是否重启由用户决定，部署时不备份旧 exe。
- 一个对话只做一件事；用户中途提出不相关的事，另开对话处理。

# 邮箱与日历兼容

- 单个服务商反馈触发的修复，先判断能否覆盖使用同一协议的其他服务。通用的认证、连接、同步、解析和交互改进放在共享层，内置平台和自定义接入共用。需要选择行为时，优先依据服务端能力或账号配置。
- 平台专用逻辑用于默认配置、授权指引和已确认的服务端差异。验证兼容性修复时，覆盖触发问题的平台、同协议的自定义入口及已有连接方式。

# 插件设置

插件提供的设置在所属设置页的标题旁显示「插件」小标。插件开关开启用紫色，关闭用灰色。新增或修改这类设置时复用宿主的小标和开关组件，显示位置开关只调整对应的显示偏好。验收以所属设置页的实际显示为准。 具体见[插件 SDK 的设置规范](docs/plugins/sdk-v1-design.md)。

# 发布打包（唯一入口）

发布资源**只允许**用 `installer\build-innosetup.ps1`（Inno Setup 7 / `installer\daozai.iss`）生成。脚本默认从零构建；`-SkipBuild` 复用 `target\<profile>` 下已有产物；`-CargoProfile dev-release` 用于自测，正式发版用默认 `release`。

产物固定落在 `dist\`，名字与历史发布一致：`Daozai-Setup-v<version>-x64.exe`、`Daozai-v<version>-windows-x64.zip`、`SHA256SUMS.txt`。zip 必须保持 `Daozai-v<version>-windows-x64/daozai.exe` 的结构（`updates.rs::release_info` 依赖它校验更新包）。上传 Release 时同时上传安装器和 zip，不能只传安装器；不要上传 `daozai-setup-custom-isolated.exe` 这类中间产物。

CI 的打包步骤也只调用 `installer\build-innosetup.ps1`；不要根据其他历史脚本判断当前打包流程。

# 本机测试版交付

dev-release 自测包由 `installer\build-innosetup.ps1 -CargoProfile dev-release` 生成，产物在 `dist\`。
是否安装/部署到 `C:\Program Files (x86)\DaozaiCustom` 由用户决定；部署时不备份旧 exe。
