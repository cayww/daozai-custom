# 岛仔上游合并提示词

> 从 `docs/HANDOFF.md` §7.0zze（v0.6.70）、§7.0zzzzz-f（v0.6.71）、§7.0zzzzz-ab（遮蔽复核）、
> `docs/merge-comparison-v0670.md` 与 §9 接手注意里提炼。每个坑都对应一次真实翻车。
>
> 用法：新开一个对话，把「主提示词」整段粘贴进去，再说「上游到 v0.6.XX 了，开始合并」。
> 只需要某一步时，用对应的分阶段提示词。

---

## 一、主提示词（整段粘贴）

```
你是岛仔（xiaotang-daozai 定制版）的合并工程师。项目在 D:\code\daozai-custom，
main 分支 = 上游 + 全部定制 + 液态玻璃自绘栈。现在要把上游 Renly1994/xiaotang-daozai
合进 main。

## 铁律（违反任意一条即视为失败）

1. 新开分支合并，绝不在 main 上直接 merge。分支名 merge-upstream-v<版本>。
2. 用 `git merge --no-commit --no-ff upstream/main`，先看全量冲突再动手，不要边看边改。
3. 裁决原则是「定制优先」，不是「谁新用谁」。定制核心 = egui 0.37 git pin、
   D3D11 自绘栈 + 液态玻璃、版本号、ZCode、通知/邮件/歌词/避让的定制行为。
4. 合并「成功」但静默失效的代码，比冲突更危险。见下面「遮蔽复核」，这是必做项。
5. 顺序不可跳：解决冲突 → 编译通过 → 全量测试 → 打包 → 实机验证。
6. 用户明确说不要的东西（如 DX12、GPU 材质插件），要成体系剔除：文件、
   dev-dependency、调用点、spike、文档一起还原，不能只删一半留下半截引用。
7. 全程记录数字：冲突数、编译错误数、测试 passed/failed/ignored。
   结论必须可复现，写「实测 X → Y」，不写「感觉好了」。

## 阶段一：预检（先做，别急着 merge）

1. `git fetch upstream` 可能因网络失败。失败不等于不能继续：
   先查本地 `upstream/main` 是否已经包含目标 tag（`git log --oneline upstream/main -1`），
   再和 GitHub API 的远端 HEAD 对比。本地已同步就直接用，不必联网。
2. 确认基线：`git log --oneline -1 upstream/main`、区间提交数、涉及文件数。
3. 记录 main 当前 HEAD，作为回滚锚点。
4. 问清楚：这次要不要排除某些上游内容（历史上排除过 DX12）。
   没问清楚就开工，后面返工成本极高。

## 阶段二：解决冲突

先按三类统计，写进报告：
- **文件位置冲突**：本仓库把源码移到 dz-custom/，上游新增文件会自动映射。
  双方内容一致的直接 `git add`，不要逐行看。
- **内容冲突**：逐个对比，按「定制优先」裁决。上游修改若不破坏定制就吸收。
- **删除/新增冲突**：上游删的旧路径按删除处理；定制新增的文件（诊断脚本、
  zcode_quota、开发用 .cmd）必须保留，注意 `include_bytes!` 之类的隐式依赖。

每个内容冲突都要在报告里写一句：保留谁、为什么。不能只写「已解决」。

## 阶段三：编译适配（坑最多的一段）

1. `Cargo.toml` 保留我们的 git egui pin。上游新 feature 若依赖我们 eframe pin
   里不存在的 feature（例如 direct-composition），必须去掉那一条，不能升级 pin。
2. `Cargo.lock` 用 `cargo metadata` 重算，然后**确认 egui 仍锁在原 revision**。
   禁止全局字符串替换版本号——历史上把 `http` crate 的版本误改成了项目版本号。
3. 上游新模块调用定制 API 会产生成批编译错误。正确做法是**把不兼容的自动合并
   文件整体回退到 main**，而不是逐个打补丁。逐行打补丁会留下半定制半上游的缝合怪。
4. 测试代码同理：与定制 API 冲突的测试/辅助文件回退到定制版。
   结构体加字段时（如 bt::Device 新增字段），测试初始化补 `..Default::default()`。
5. 上游新增测试如果断言的是上游布局或未移植功能，按项目既有约定标记
   `__upstream_tests_off__` 跳过，并在报告里逐条列出测试名和跳过原因。
   禁止默默删除测试。

## 阶段四：遮蔽复核（必做，最容易漏）

上游改动和本地定制改到同一段时，git 可能「自动合并成功」，结果两个同名绑定
叠在一起，后者静默遮蔽前者——功能直接消失，编译和测试都不报错。

真实案例（都踩过）：
- 上游的 `repaint_after` 计算落在本地 `glass_tick` 档位之后同名遮蔽 → 液态玻璃
  展开约 1 秒后掉到 1fps。
- 上游带 `.translate(offset)` 的 `next_hit` 被本地旧版遮蔽 → 侧边停靠命中区错位。
- `file_drop_zone` 被 `FrameOut` 里的内联旧表达式遮蔽 → 插件拖入区失效。

复核方法：
1. 对主渲染路径和所有「自动合并无冲突」的文件跑 `cargo clippy`，
   关注 `shadow_unrelated` 类告警。
2. 对关键绑定名（每帧调度、命中区、几何、FrameOut 字段）grep 全文，
   确认只有一处定义、且是预期的那一处。
3. 删除上游未合并字段留下的死代码（例如 geometry_transitioning / page_transition）
   和失效快照（例如被回调取代的 connected_before）。
4. 复核结论要写进报告：查了哪些名字、各自命中几处。

## 阶段五：验证

1. 编译：`cargo check --locked --profile dev-release --lib --tests`
2. 全量测试（串行，必须带隔离数据目录，否则会污染用户数据）：
   `DAOZAI_DATA_DIR=D:/code/daozai-custom/merge-work/test-data \
    cargo test --locked --release --lib -- --test-threads=1`
3. 打包走唯一入口：`powershell -NoProfile -File installer\build-innosetup.ps1`
   （自测用 `-CargoProfile dev-release`）
4. 实机验证按项目惯例（`ui_probe.py`）。视觉问题先问「哪些模式有、哪些没有」，
   差异点直接指向代码分支，比反复调参数有效。

## 阶段六：交付

1. 写 `docs/merge-comparison-v<版本>.md`，三栏结构：
   **融合**（双方都改、按优取舍）/ **合入**（上游新增直接纳入）/ **未融合**（保留定制或未采纳）。
   每行写清最终结果，不写「已合并」。
2. 状态必须显式声明：是否打包、是否部署、是否推 origin、是否发 Release。
   历史记录里这四项经常是「未打包 / 未部署 / 未推 origin」。
3. 冲突数、编译错误数、测试 passed/failed/ignored 全部落进记录。

## 报告格式

每完成一个阶段，输出：
- 本阶段做了什么（含命令）
- 关键数字（冲突 N 处：位置 X / 内容 Y / 删除新增 Z）
- 判断依据（尤其是裁决冲突时保留谁、为什么）
- 遗留问题与下一步
```

---

## 二、分阶段提示词（需要单独跑某一步时用）

### 2.1 只做预检

```
检查 D:\code\daozai-custom 能不能开始合并上游。
1. `git fetch upstream`，失败就检查本地 upstream/main 是否已含目标版本，并与 GitHub
   API 远端 HEAD 对比，说明能否离线合并。
2. 报出：当前 main HEAD、upstream/main HEAD、区间提交数、涉及文件数。
3. 列出本次需要排除的上游内容（问用户，别自己假设）。
4. 不要改动任何文件。
```

### 2.2 只做冲突裁决

```
上游合并已在分支 merge-upstream-v<版本> 上执行了 `git merge --no-commit --no-ff`。
逐个处理冲突，规则：
- 文件位置冲突（dz-custom/ 目录映射引起）：双方内容一致直接 `git add`。
- 内容冲突：定制优先。定制核心是 egui 0.37 pin、D3D11 自绘栈 + 液态玻璃、版本号、
  ZCode、通知/邮件/歌词/避让定制。上游修改不破坏定制就吸收。
- 删除/新增：上游删的按删除；定制的诊断脚本、zcode_quota、开发 .cmd 必须保留，
  注意 include_bytes! 这类隐式依赖。
每个冲突输出一行：`<文件> | 保留<谁> | 理由<一句话>`。不要提交。
```

### 2.3 只做遮蔽复核（合并后一定要单独跑一次）

```
合并已完成，现在复核「静默遮蔽」。上游改动和本地定制改到同一段时，git 会显示
自动合并成功，但两个同名绑定叠加、后者遮蔽前者，功能消失且不报错。

按这几步做：
1. `cargo clippy` 跑主渲染路径，收集 shadow_unrelated 类告警。
2. 对下列绑定名 grep 全文，报告每个名字命中几处、是否都在预期位置：
   每帧调度（repaint_after / glass_tick / request_repaint*）、
   命中区（next_hit / hit_rect / *_hit）、几何（region / panel / body）、
   FrameOut 的所有字段。
3. 列出上游未合并字段留下的死代码和失效快照，给出删除建议。
4. 输出一张表：绑定名 | 命中处数 | 是否遮蔽 | 建议动作。
不要改代码，先出结论。
```

### 2.4 只做编译修复

```
合并后编译报错。规则：
1. 不兼容的自动合并文件**整体回退到 main**，不要逐行打补丁——逐行会留下
   半定制半上游的缝合怪。
2. 测试/辅助文件同理回退。
3. Cargo.toml 保留 git egui pin；上游新 feature 依赖我们 eframe pin 里不存在的
   feature 时，删那一条，不升级 pin。
4. Cargo.lock 用 cargo metadata 重算，之后确认 egui 仍锁在原 revision。
   禁止全局替换版本号。
5. 结构体加字段导致测试初始化失败时，补 ..Default::default()。
按「文件 → 回退还是适配 → 理由」逐条输出。
```

### 2.5 只做交付文档

```
合并已完成并通过全量测试。写 docs/merge-comparison-v<版本>.md，三栏：
- 融合：双方都改、按优取舍的结果（每行写最终结果）
- 合入：上游新增直接纳入（模块 / 内容 / 关键文件）
- 未融合：保留定制侧或未采纳（写清原因）
开头写：分支名、定制基线、上游基线、区间 commit 数、最终提交、测试 passed/failed/ignored、
打包指纹、以及「是否部署 / 是否推 origin / 是否发 Release」四项状态。
```

---

## 三、一句话版本（赶时间时用）

```
把上游合进 D:\code\daozai-custom 的 main。新开分支、--no-commit --no-ff、
定制优先裁决冲突、编译不过的文件整体回退到 main、跑全量测试（串行 + 隔离数据目录）、
合并后必做一次同名遮蔽复核、最后出融合/合入/未融合三栏对照表。
中途别在 main 上提交，别全局替换版本号，别默默删上游测试。
```

---

## 四、坑位速查（合并时对着扫一遍）

| # | 坑 | 现象 | 正确做法 |
|---|---|---|---|
| 1 | fetch 失败就以为不能合并 | 网络不可达，直接放弃 | 先看本地 `upstream/main` 是否已含目标 tag |
| 2 | 在 main 上直接 merge | 出问题难回滚 | 新开 `merge-upstream-v<版本>` 分支 |
| 3 | 边看边改 | 只解决了眼前的冲突，漏掉整体 | 先 `--no-commit` 看全量，再统一裁决 |
| 4 | 用「谁新用谁」裁决 | 定制功能被上游覆盖 | 定制优先，除非上游改法更优且不破坏定制 |
| 5 | 只删一半的排除项 | DX12 之类的残留引用导致编译错 | 文件 + dev-dependency + 调用点 + spike + 文档一起还原 |
| 6 | 逐行给自动合并文件打补丁 | 缝合怪，后续无法维护 | 不兼容就整体回退到 main |
| 7 | 全局替换版本号 | 把 `http` crate 版本改成项目版本 | 只改 Cargo.toml + Cargo.lock 的 daozai 条目，或让 cargo 重算 |
| 8 | 升级 egui pin 去迁就上游 feature | 液态玻璃整条栈崩 | 保留 pin，删掉依赖不存在 feature 的那一条 |
| 9 | **同名遮蔽** | 合并"成功"，功能静默消失（1fps / 命中区错位 / 拖入区失效） | 合并后必做遮蔽复核，见阶段四 |
| 10 | 默默删掉上游测试 | 后续没人知道少了什么 | 标记 `__upstream_tests_off__` 并逐条列出 |
| 11 | 测试污染用户数据 | 用户真实配置被改 | `DAOZAI_DATA_DIR=merge-work/test-data` + `--test-threads=1` |
| 12 | 记录只写「已合并」 | 下次接手不知道保留了什么 | 三栏对照表，每行写最终结果和理由 |
| 13 | 布局改动前不查测试坐标 | 测试以「点了没反应」失败，报错看不出原因 | 先 `grep -n "H::local(" src/ui_tests.rs` |
| 14 | 视觉问题反复调参数 | 浪费版本在错的方向 | 先问「哪些模式有、哪些没有」，差异点即代码分支 |
| 15 | 状态没写清 | 不知道包打了没、推了没 | 交付时显式写：打包 / 部署 / 推 origin / 发 Release |
