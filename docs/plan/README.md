# Native Core 开发计划入口

状态：`IN_PROGRESS`
最后完成：M04 — 外部数据与 Solana（DONE，CLI/离线切片）；当前 M05 IN_PROGRESS。
M03a–M03f 的 CLI/离线切片已完成：任务中心、固定读写批次、观察、准备记录和 RPC 诊断证据。M04a/M04b 的 CLI/离线切片已完成：Native 会话凭据 UI、Explorer V2 查询、恢复/取消/秘密扫描及阶段提交检查。M04c 也已完成独立 Solana HTTP、genesis 核验、SOL/SPL/Token-2022 固定读批次及取消/恢复。M05a 已移除旧密钥入口、秘密导出、孤立队列和 Solana JS SDK/bip39 依赖，前端 69 项及 lint/build 通过。M05b 已完成 CLI/离线切片：ABI/单位工具改由 Native，旧 RPC 历史扫描和 ethers 依赖已移除；Rust 175 项、前端 75 项及 fmt/clippy/lint/build/Tauri check 通过。M05c 已完成 Native 固定网络/Gas 与账户读取组、持久化/网络核验/精确数量和取消/恢复，Rust 182 项通过，IPC/schema v11。当前 M05d 收尾视图/签名草稿、旧合约入口与构建环境；本会话将完成 M05 全部剩余部分。整体迁移及桌面实机验证未完成。

2026-10-06：用户授权按审计结果继续生产迁移并按阶段创建本地 Git 提交。旧有“迁移 DONE”结论撤回；当前可验证事实和验收条件见 implementation-map.md。

本目录是 Native Core 改造的执行控制面。它记录代码约束、阶段依赖、当前进度和可验证证据，使新的开发会话在不依赖聊天记录的情况下继续工作。

## 1. 文档职责

| 文档 | 唯一职责 |
|---|---|
| [code-constraints.md](code-constraints.md) | 所有阶段都必须遵守的产品、架构、安全、代码和测试约束 |
| [implementation-map.md](implementation-map.md) | 阶段顺序、依赖、状态和完成条件 |
| [migration-status.md](../architecture/native-core/migration-status.md) | 当前可验证的迁移范围；历史完成声明不作为新验收证据 |

架构结论不在这里重新定义。其权威来源依次为：

1. `CONTEXT.md`：规范术语。
2. `docs/adr/`：已接受且难以回退的决策。
3. `docs/architecture/native-core/architecture-plan.md`：架构决策图与开放问题。
4. `docs/architecture/native-core/repository-structure.md`：通过原型后才可冻结的候选结构。
5. 本目录：执行顺序与工程约束。

发生冲突时，停止相关实现并记录冲突；不得通过修改较低层文档静默覆盖较高层决策。

## 2. 状态定义

阶段只使用以下状态：

- `BLOCKED`：前置条件未满足，禁止实现。
- `READY`：前置条件满足，尚未开始。
- `IN_PROGRESS`：已有一个明确执行者正在处理。
- `VERIFYING`：实现结束，正在完成质量门槛和人工核验。
- `DONE`：所有完成条件均有证据。
- `SUPERSEDED`：被新阶段或新决策明确替代，并附原因。

任务检查项使用：

- `[ ]` 未开始
- `[~]` 进行中
- `[x]` 已完成并有证据
- `[!]` 阻塞，必须说明原因
- `[-]` 经记录后取消或不适用

只有代码存在不能视为完成。`[x]` 必须能从任务书的验证记录、测试输出或明确的人工核验中追溯。

## 3. 每次开发会话的恢复协议

新的开发代理必须按顺序执行：

1. 完整阅读本文件、`code-constraints.md`、`implementation-map.md` 和当前阶段任务书。
2. 阅读当前阶段任务书列出的架构来源，不把旧 Web 架构当作目标架构。
3. 用只读命令检查工作区状态和已有差异；所有未知改动均视为用户改动并保留。
4. 对照任务检查项与实际代码、测试结果；不能仅相信旧会话留下的状态文字。
5. 在“会话接力”中填写执行者、开始时间、当前动作和已知阻塞，再修改代码。
6. 每完成一个可独立验证的工作单元，立即更新检查项和证据记录。
7. 结束会话前更新“最后已验证位置”和“下一精确动作”，即使阶段尚未完成。

若文档状态与代码不一致，以可复现证据为准，并在任务书中修正状态及说明原因。

## 4. 阶段推进规则

- 同一时间只允许一个主阶段处于 `IN_PROGRESS` 或 `VERIFYING`。
- 不因为后续阶段看起来容易而越过依赖。
- 当前阶段达到 `DONE` 后，先把原型证据反馈到对应架构 ticket，再展开下一阶段的详细任务书。
- 未来阶段在 [implementation-map.md](implementation-map.md) 只保存目标和依赖；未到达决策前沿时不提前冻结文件布局、依赖版本和接口。
- 原型只能提供证据，不能被整体复制为生产结构。
- 若证据推翻已接受边界，记录具体失败场景及受影响的 ADR/B 编号，等待决策后继续。

## 5. Git 与文档持久性

- 本次用户已明确授权阶段性的 `git add` 和本地 `commit`。每次只暂存已审查的明确路径，检查 staged diff 和秘密/产物；不推送，不改变分支，不重写历史。
- 允许 `git status`、`git diff`、`git log` 等只读检查。
- 仅本入口、implementation-map.md、migration-status.md 纳入 Git；其余本地架构历史仍忽略，不批量提交整个 docs/。
- “可恢复”在当前约束下指会话/模型上下文丢失后可从本地文档恢复；若需抵抗磁盘丢失，必须另行批准备份方案。

## 6. 当前边界

Phase 01 已归档。当前在现有 crates/engine 与 src/native 边界内推进生产迁移；不恢复 prototypes/，不为目录美观创建空 crate。阶段质量门槛不因历史文档标记 DONE 而跳过。
