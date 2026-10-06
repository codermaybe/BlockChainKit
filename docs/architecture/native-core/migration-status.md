# Native Core migration status

更新时间：2026-10-07

状态：IN_PROGRESS。此前“生产迁移完成”结论已由审计撤回。

EVM 读取、会话写入、固定读写 Batch、Observation 和任务中心已接 Native；M03f 报价记录与 RPC 证据已完成 CLI/离线切片。Native 会话连接凭据和 Explorer V2 的 CLI/离线切片已完成；Solana 余额读取也已接 Native；旧密钥工具已移除；ABI/单位描述与旧历史扫描收尾已完成 CLI/离线切片；Gas/链数据与账户读取组已接 Native；最终视图/构建入口收尾已完成，M05 DONE（CLI/离线验收）；M06 CI 和平台验证 READY。

当前阶段、验收和提交证据以 docs/plan/implementation-map.md 为准。下列 2026-09-19 清单是历史迁移声明，不作为本轮验收通过证据。

M01 已验证完成：RPC/网络/ABI 接线修复、回执 pending 语义、契约 fixtures；前端 13 测试、Rust 72 测试、lint/build/fmt/clippy/Tauri check 通过。M02 已完成单笔原生币转账与通用 ABI 合约写垂直切片；Rust 86 测试、前端 20 测试及 CLI gates 通过。整体迁移仍在进行，不能据这些切片推断全部 EVM/Solana 或桌面实机验证完成。

生产目录结构见 [`production-repository-structure.md`](production-repository-structure.md)。

## 当前可验证范围（M02–M05）

- Rust Session Identity、不可变 quote/digest、Native fee/nonce/ABI/amount 校验。
- 广播前原子持久化 hash/intent/nonce ownership，重复确认至多一次广播。
- Submitted/Indeterminate 与显式 receipt reconciliation；进程崩溃恢复不重发。
- 单笔转账和通用合约写界面已接入。
- 通用 EVM RPC queries 已进入同一 Finite Operation 引擎，含方法白名单、身份核对、trace、取消、错误分类、大小限制、恢复与请求幂等；旧 rpc_read command 已删除。

任务中心已接持久化任务/Trace 分页、取消及写回执核对；原生币/ERC20 写 Batch 已接 Native 固定父/子计划、总预算预检、有序 nonce、取消/不确定停止与显式回执核对。重启后未提交子任务保持停止；已提交项只核对回执。

M03d 读取批次已接固定地址列表、独立元数据/余额记录、Native 有界并发、取消与恢复；缺少 token decimals 时保留原始值，不默认使用 18。ABI 编解码失败不再挂起，ABI 解码后的凭据回显在持久化前拒绝。

M03f 基线：Rust 完整 139 项通过（6 ignored），前端完整 48 项通过；lint/build/fmt/clippy/Tauri check 通过。IPC v7，schema v8 保留 v1–v7 records。没有真实链或 packaged GUI 核验。

旧 send_evm_transaction/sign_transaction 与 Tauri 重复 HTTP 依赖已删除；依据 ADR-0004，移除初期范围之外的多身份 ERC20 归集入口。

M03e Native Observation 已接固定过滤器/轮询预算、串行 HTTP、原子 checkpoint、暂停和 Dormant 恢复。遵循 ADR-0003，继续创建关联新任务，继承游标与剩余预算；重启不联网。区块 hash 变化停止并保留证据；不承诺事件 finality，WebSocket 尚未接入。关联继续、预算/空间/并发边界、子进程崩溃和 claim/launch 间恢复均有离线回归证据。

M03f 的报价现在有独立持久化 Read Preparation，成功后关联冻结写计划，失败/取消/中断可重建。quote/validate/batch_preflight/reconciliation RPC 的参数、响应、耗时和底层错误进入 Trace；大 payload/revert data 保留为 artifact。失败/取消/晚到结果、报价崩溃、真实 RPC 超时与完整 revert artifact 均有离线回归证据。

M04a/M04b 当前切片：公开 RPC 配置与 Native 会话凭据分离，绑定/替换/忘记由 Rust 管理；前端只查询状态、指纹和 revision，重启后凭据失效。EVM Native 读取/写入/Batch/Observation 自动捕获对应绑定。Explorer balance/有界 txlist 经 V2 GET、独立 Port 和 durable Finite Operation 执行；chain selector 保留第三方 provenance，不充当 observed network identity。记录请求、精确数量、安全响应/失败证据和耗时，可取消/恢复/分页查询，幂等 replay 不重新 HTTP。IPC v8/schema v9，保留 v1–v8 records 与准备/固定写计划关联。

M04a/M04b 验证：Rust 完整 152 passed / 0 failed / 6 ignored，最终相关切片 24 项复验；前端完整 21 文件/61 项；fmt/clippy(-D warnings)/lint/build/Tauri check 通过。覆盖第三方协议、精确数量、取消/晚到/恢复/容量、会话凭据与回显扫描、v8 准备关联迁移、跨语言 fixtures、草稿清理与切换链后的迟到结果拒绝。未使用真实 API 或链，packaged GUI 仍待 M06 核验；既有大 chunk 提示保留。

M04c：现有 Solana SOL/SPL/Token-2022 余额入口已改为独立 Native HTTP/Domain/Port 与持久化父/子读取批次。完整 genesis 与 confirmed commitment 固定，mint 先核验 program/初始化/精度，再核验账户归属、数量与 slot；未知/缺失/超限明确失败。u64 lamports/slot 与有界 u128 token sum 通过 IPC 精确字符串展示，不使用 EVM identity 字段；各读独立 slot，不宣称原子快照或可转出余额。Native 调度/取消/timeout、晚到结果、process-crash/claim recovery、幂等重建、会话绑定和编码回显保护均已接。删除 JS providerFactory/balanceService。

M04c 验证：完整 Rust 169 passed / 0 failed / 7 ignored（6 个 crash fixtures 由父测试执行）；前端完整 24 文件/69 项；fmt/clippy/lint/build/Tauri check --offline --locked 通过。IPC v9/schema v10 保留 v1–v9，增加共享 Solana fixture 与 v9 Explorer 迁移回归。仅离线 mock/loopback，无真实链或 packaged GUI 核验。

M05a：依据 ADR-0010/0006 移除旧钱包生成/恢复、批量密钥工具、Solana 虚荣地址/秘密导出及 JS WalletManager；删除孤立 staged UI/队列，只保留输入拆行和公开 CSV 展示 helper。转账和链数据保留 Native 接线，导航不再包含钱包管理区。@solana/web3.js/bip39/孤立 overrides 删除，lockfile 收敛 50 个包，无保留版本升级。前端 24 文件/69 项、lint/build 通过，主包 1190.39 kB，既有大 chunk 提示保留；本次没有 Rust/IPC/schema 变更或 packaged GUI 核验。

M05b：ABI 描述由 Native 同一 Alloy parser 生成，支持重载/tuple/事件 indexed 与 mutability，输入/输出和深度/数量显式有界，非法/重复签名持续报错。单位转换复用交易准备的精确 uint256 parser；这些本地草稿工具没有网络、秘密或持久化操作。UI 隐藏旧派生值、清理 timer/拒绝迟到回复。依据 ADR-0006 删除旧 React RPC 区块历史扫描，保留 1..=500 条 Native Explorer Operation；删除 abiService、ethers 及 10 个包，无新增/保留版本升级。协议 v10/schema v10，新共享草稿 fixture 与旧持久化记录语法不变。完整 Rust 175 项/7 ignored、前端 27 文件/75 项（maxWorkers=2）、fmt/clippy/lint/build/Tauri check 通过；默认 worker 并行运行曾遇到启动超时，已限并发复验。主 JS 1125.06 kB，仍有大 chunk 提示，无真实链或 packaged GUI 核验。

M05c：固定网络/Gas（3 子项）和账户（2 子项）查询复用 Native Read Batch/Finite，逐项核验网络，typed diagnostics 在成功落盘前校验字段/hash/数量，上限明确。精确字符串、gasLimit 的 gas 单位和真实独立费率替代 Number 及假 maxFee。UI 显式启动单网络读取，不无限刷新/fan-out；任务中心可重建/取消，重启/replay 不重新 HTTP。IPC/schema v11 保留 v1–v10，新增共享请求 fixture。Rust 182 项/7 ignored、fmt/clippy/Tauri check 和当前前端 85 项/lint/build 通过。

M05d：旧合约余额页（手动 ABI/猜测 ETH 18 位）移除，保留 Native 通用合约交互与代币批量余额。视图随页签隐藏/切链/换 RPC 释放并拒绝迟到回复；签名草稿导入即清、切链清理、准备期间禁改，替换草稿隐藏旧写计划；已授权 Native 执行继续保留持久化记录。任务中心统一展示状态；缺失合约结果不当成功、空字符串明确显示，历史日期转换先核验精确范围。Vite 禁止 .env 和自定义前缀环境注入，RPC 只用公开运行时配置，凭据仍在 Native 会话；Tauri binary root 禁止 unsafe。

M05 最终验证：Rust 182 passed / 0 failed / 7 ignored（6 个 crash fixtures 由父测试执行），前端 32 文件/85 项；fmt/clippy(-D warnings)/lint/build/Tauri check --offline --locked 全部通过。合成 VITE 秘密哨兵未进入最终 4 个构建产物；JS 主包 1105.86 kB，既有大 chunk 提示保留。M05c 本地提交 027ae44；M05d 明确 29 路径审查后另存，不提交本地配置、依赖、产物、数据库或日志。

剩余：M06 CI Rust/前端 gates 与桌面打包/IPC/跨平台/a11y 核验（READY，尚未执行）。M04 现有入口及 M05 全部 CLI/离线验收完成；整体迁移仍 IN_PROGRESS。Solana 更广泛的诊断/观察/签名属于后续能力，不能从余额切片推断已完成。

## 2026-09-19 历史迁移声明

- EVM chain identity、native balance、transaction count
- ABI contract reads and result decoding
- Native and ERC20 batch balance reads
- Basic chain data, multi-chain gas, transaction history and event log polling
- Native transfers, ERC20 transfers, ERC20 aggregation and ABI contract writes
- EIP-1559 transaction construction, secp256k1 signing and raw transaction broadcast

## 2026-09-19 历史边界声明

- `src/native/client.js` 是前端唯一的 Tauri 调用边界。
- `src-tauri` 只负责 composition root、DTO/command adapter 和 Rust event forwarding。
- `crates/engine` 负责 domain validation、durable Operation、RPC adapter、ABI 编解码和 signing。
- `src/services/evm/abiService.js` 只保留 ABI 展示解析，不执行链上请求或签名。
- Solana provider 仍属于独立能力线，未被 EVM 迁移删除影响。

## 清理结果

- 已删除 `prototypes/foundation`。
- 已删除旧 EVM `providerFactory`、`signerFactory`、`contractService` 及对应过时测试。
- 已删除构建产物目录 `build/`、`dist/` 和 prototype 依赖/构建目录。

## 2026-09-19 历史验证记录

- Rust engine tests: 18 passed.
- Rust signer test: passed.
- Tauri `cargo check --offline`: passed.
- `git diff --check`: passed.
- Frontend lint/build/test commands may exceed the current sandbox process timeout without output; rerun them in the normal development environment when needed.
