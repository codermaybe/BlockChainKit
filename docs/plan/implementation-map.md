# Native Core 生产迁移计划

状态：IN_PROGRESS；执行者：Codex；开始：2026-10-06。
基线：e552404。用户授权阶段本地提交；不推送，不重写历史。

## 审计结论与边界

2026-10-06 初始审计发现：读取引擎已有实现但生产接线不完整，写入绕过 Operation，React 持有秘密、队列和轮询。M00–M05 已完成相应生产接线与旧入口收尾；当前剩余验收为 M06。
本计划替代旧生产 DONE 标记和下方历史阶段依赖，不把未验证项目计为完成。
遵循现有 CONTEXT/ADR 的秘密不持久化、不可变计划、禁止自动重广播等不变量。

## 阶段与验收

| 阶段 | 状态 | 交付及完成条件 |
|---|---|---|
| M00 计划与提交边界 | DONE | 持久化本计划；选择性跟踪文档；本地 .env 停止跟踪并保留磁盘文件；明确检查 staged diff |
| M01 接线与基线 | DONE | 默认 RPC 与网络标识一致；ABI JSON/重载/多返回值完整；无回执不显示成功；补齐 IPC fixtures；离线前后端检查 |
| M02 秘密与写入生命周期 | DONE | Rust 会话身份；Native prepare/fees/nonce/ABI；冻结计划；持久化 broadcast intent；最多一次广播；不确定结果与显式 reconcile；重复/崩溃/秘密扫描 |
| M03 Operation/Batch/Observation | DONE | UI 重建、取消、Trace；不可变 Batch 和子记录；Rust 有界调度与观察游标；删除执行旁路 |
| M04 外部数据与 Solana | DONE（CLI/离线切片） | Explorer 与 Solana HTTP 在 Rust；凭据与设置分离；原生网络身份；独立协议语义与离线 stub 验证 |
| M05 依赖与旧入口收尾 | DONE（CLI/离线验收） | 去掉 JS 链/密钥 SDK 权威调用；依架构移除不属于核心的旧密钥工具；统一用户可见失败/待确认状态 |
| M06 质量与平台验证 | READY | Rust fmt/clippy/test + 前端 lint/test/build 纳入 CI；恢复与秘密扫描；桌面打包/IPC 演练。GUI/平台未核验时维持 VERIFYING |

## 每阶段提交规程

1. 保留用户既有改动；本次已有 package 的 Tauri API 依赖是生产所需，核验后在 M01 明确纳入。
2. 检查 git status、完整 diff、diff --check、untracked 与 ignored 文件。
3. 仅 git add 明确路径；禁止 add . 或 add -A；不要暂存依赖目录、target、dist、数据库、日志、.env、credentials 或本地工具配置。
4. 检查 git diff --cached --name-status/--stat/--check 及完整内容；核对 allowlist。
5. 通过阶段检查后本地 commit。未完成验证如实记录，不写“全部迁移完成”。

## 会话接力与证据

- 2026-10-06 Codex：审计与基线差异核验完成。开始 M00/M01。
- M00：计划与 staged diff 已核验；.env 仅从索引移除，磁盘文件存在；.env.example 只有空值；其他本地 docs/ 和工具配置仍忽略。
- 上轮最小复现：默认 RPC 空、expected_network=undefined、预设 ABI JSON.parse SyntaxError。
- 基线 cargo test --offline --locked：18 unit + 5 artifact 通过；contract_fixtures 的 5 个 golden 测试因缺失 fixtures/ipc/*.json 失败（其余 3 个通过）。前端检查仍进行中。
- M00 本地提交：51069a2。
- M01：默认 RPC/网络元数据、IPC ABI 序列化、human-readable ABI、重载选择、多返回值、回执 pending 语义已修复；fixtures/ipc 的 5 个文件恢复。
- M01 验证：前端 lint 通过；5 文件/13 测试通过；Vite build 通过（4873 modules，仍有大 chunk 提示）；Rust 72 测试通过，1 live 测试未启用；Rust fmt/clippy(-D warnings) 通过；Tauri cargo check --offline --locked 通过。
- Rust secret_scan 本机 bind 在沙箱内 PermissionDenied；同一套离线测试在批准的沙箱外执行后 6 项全部通过，未访问真实链。
- 已新增 scripts/check-staged.js：必须提供精确 allowlist，拒绝本地配置/构建产物/数据库及已知凭据格式，最后执行 staged diff --check；仍需人工审阅内容。
- M01 本地提交：e744e21。
- M02：Rust session identity（zeroizing、opaque reference、容量限制）；Transfer/TokenTransfer/ABI intents；Native 精确金额、网络/nonce/gas/余额/费用核验；固定计划 digest/到期/完整性校验；确认后开始独立 Write lifecycle。
- M02：broadcast intent + known hash + nonce ownership 原子持久化；CAS 与提交 lane 防止重复广播；响应丢失为 Indeterminate；重启前/后 intent 的子进程崩溃测试；显式 receipt reconciliation；已广播取消返回 too_late。
- M02：单笔原生币转账、通用合约写 UI 接入 Native prepare/authorize/reconcile；不再构造 JS Wallet 或编码写 calldata；退出视图清理订阅，不取消已经授权的 Native 执行。
- M02：协议 v2；SQLite schema v3（保留 v1/v2 read records，nonce_claim）；常见认证 URL 要求单独会话凭据；浏览器设置仅持久化明确非秘密字段；RPC read 方法白名单/timeout/大小限制已移入 core adapter。
- M02：发现已有 reopen 测试在终态与执行器 teardown 间竞争；增加 wait_for_idle 确保资源交接，保留单 writer lock。
- M02 验证：Rust 86 passed / 0 failed / 2 ignored（live RPC 未启用；crash fixture 由父测试实际执行）；前端完整 8 文件/20 测试通过，最后设置/客户端/确认面板改动的 10 项针对性回归通过；lint、Vite build、Rust fmt/clippy(-D warnings)、Tauri cargo check --offline --locked 通过。
- HTTP/signature 测试仅连接 loopback stub，核对实际已签名交易的 chain/nonce/gas/maxFee/value，并扫描 DB/trace/request 无测试密钥；没有连接真实链。
- M02 结束时剩余：batch sender 与多身份 aggregator 仍调用旧 send_evm_transaction/sign_transaction，M03/M05 必须替代/移除；其他 RPC reads 尚未纳入 Finite record；报价的细粒度 RPC trace、Operation Center、Native observation 仍待 M03。
- 完整连接凭据 UI、Explorer、Solana、旧密钥工具与 SDK 清理仍待 M04/M05；本次没有 packaged GUI/IPC/a11y 实机核验，M06 不能宣称 DONE。
- 最后已验证位置：M04a–M04c；基线 eec1529 干净。2026-10-06 Codex 开始 M05a：依据 ADR-0010/0006 移除旧钱包生成、派生/秘密导出与 Solana 虚荣地址入口，清理孤立 JS 队列及依赖。M05b 仍需处理 ABI 描述和交易历史编排；M06 尚未开始。
- M03a：任务中心从 Native journal 分页重建；Trace 分页；取消响应显示 too_late；固定写计划确认/回执核对沿用 Native 面板；关闭视图释放订阅，旧异步响应不会覆盖新视图。订阅先于查询，resync/5 秒查询修复事件丢失；列表按 last_event_seq 拒绝旧状态。
- M03a 验证：前端完整 10 文件/27 测试通过，lint、Vite build 通过；包括订阅/查询竞争、晚到监听器清理、取消竞争、Trace cursor、重新打开待核对写记录。尚未做 packaged GUI 演练。
- M03a 本地提交：a87f9ed。
- M03b：通用 RPC read intent 使用同一持久化 Finite executor；方法枚举/参数上限在 domain 验证，读取前 probe 身份；继承 Trace、取消、错误分类、timeout/response bounds、artifact、幂等及重启恢复。删除旧 rpc_read command/core helper 和无生产调用方的 JS 回执轮询。
- M03b：SQLite schema v4 显式标记新增 method/result 记录语法，避免 schema v3 旧程序接管；v1/v2/v3 向前迁移及既有写记录/请求 claim/nonce ownership 保留有回归证据。
- M03b：IPC v3 + rpc-inspection capability，Rust/JS 共用 rpc-start fixture；查询/账户 IPC 均核对 protocol；取消/中断不投影为成功，StructuredError 保留 code/detail/sources。Native JSON 保存精确大整数；JS 遇到无法精确表示的整数明确报错，可在任务中心检查原文。
- M03b：嵌套 JSON/键/十六进制及十进制等值凭据回显在持久化前拒绝；本机 stub 验证读取复用 request_id、参数变更冲突、错误/身份不符、取消、大小上限、重启不重发。
- M03b 验证：最终完整 Rust 92 passed / 0 failed / 2 ignored；前端完整 11 文件/29 测试通过，最后 RPC 精度/fixture 回归 5 项通过；lint、Vite build、Rust fmt/clippy(-D warnings)、Tauri cargo check --offline --locked 通过。构建仍有既有大 chunk 提示；没有真实链请求或 packaged GUI 核验。
- 2026-10-06 Codex 继续 M03c：工作区基线干净（538d59f），开始 Native 固定转账批次、原子父/子记录、nonce 顺序、有界执行和取消/恢复。
- M03b 本地提交：538d59f。
- M03c：Native 固定转账批次（1..=50 子项、单签名身份/网络/资产），总 value/最高 gas fee/代币余额预检；冻结有序 nonce、独立 child digest。SQLite schema v5 原子保存父/子 plan、request claim 和 membership；v1/v2/v3/v4 记录保留。
- M03c：父计划一次确认，子任务禁止通过单笔接口单独授权；有界 Native submission lane；每笔重验 network/nonce/gas/fee/balance 后复用单笔 write lifecycle。回应丢失立即停止后续发送；取消只停止未提交子任务，已提交记录保留。重启未提交项 Interrupted，已有广播意图项 Indeterminate；不会重放或自动继续。
- M03c：BatchTokenSender 移除 JS Wallet/ABI/nonce/gas/queue；固定评审、持续状态、CSV 导出、批次/子任务在任务中心重建与显式回执核对；晚到响应及过期 snapshot 不覆盖新视图。IPC v4 + evm-write-batch capability；Rust/JS 共用 batch-prepare fixture。
- M03c：依 ADR-0004 移除初期范围之外的多身份 ERC20 aggregator；删除 send_evm_transaction、旧 sign_transaction（固定 1 Gwei）和 Tauri 的 reqwest 0.12/hex/alloy-primitives 直接依赖。锁文件仅删旧依赖链，无无关升级；signing 模块不再公开，所有生产 EVM 广播唯一 owner 在 engine adapter。
- M03c 验证：完整 Rust 103 passed / 0 failed / 3 ignored（两项 crash fixtures 由父测试实际执行，live RPC 未启用）；最后父/子及实际签名回归 13 项、总预算专项通过。前端完整 13 文件/36 项，最后面板 8 项通过；fmt/clippy(-D warnings)、lint/build、Tauri cargo check --offline --locked 通过。本机 stub 核验原生币/ERC20 实际签名、不同 hash、有序 nonce、预算金额/费用/代币不足；无真实链或 packaged GUI 演练。
- 剩余：Read Batch（BatchBalanceChecker）仍由 JS 调度；Observation（ContractEventListener）仍在 React 轮询；quote/validate 的细粒度 RPC trace 与失败准备的记录仍待补齐。因此 M03 维持 IN_PROGRESS，不宣称全部 Batch/Observation 完成。
- 2026-10-06 Codex 继续 M03d：基线干净（44a9e86）；开始固定余额读取批次、Rust 调度及无猜测的 ERC20 元数据；同步修复 ABI 解码失败挂起与凭据回显保护。
- M03c 本地提交：44a9e86。
- M03d：固定余额读取批次（1..=50 地址、并发 1..=8），父/子记录及 request claims 原子保存；50 个 ERC20 地址另有 symbol/decimals 两个独立元数据 Operation（总行上限 52）。复用 Finite 状态机/Trace/取消；原子预留全局并发容量，无无限等待队列；重启不自动重跑。
- M03d：BatchBalanceChecker 删除 ethers 校验/单位运算、JS 队列与猜测 decimals=18；Native DTO 保留原始值和精确显示值，元数据失败可见。任务中心支持 Read Batch 的 reload/分页结果/取消/CSV；草稿变化不改变已启动批次。IPC v5，schema v6 保留既有 v1–v5 records 与 membership。
- M03d：共用 Finite 执行器的 ABI 输入/响应编解码错误改为持久化 Failed，避免一直 Running；adapter 在 ABI 解码后执行凭据回显保护，真实 stub 证明明文及 ABI hex 编码秘密不进入 DB/trace/artifact。expected network 统一支持 uint64，避免读取侧只接受 32 位网络标识。
- M03d 验证：完整 Rust 113 passed / 0 failed / 4 ignored（新增 read crash fixture 由父测试实际执行，live RPC 未启用）；前端完整 15 文件/39 项；fmt/clippy(-D warnings)、lint/build、Tauri check --offline --locked 通过。确定性屏障验证实际三路并发及全局容量；包含 request replay/conflict、取消、元数据失败、解码失败、错误网络、子进程崩溃恢复、真实 RPC 精度及秘密扫描。
- 剩余：Observation 仍在 React 轮询；quote/validate 的细粒度 RPC trace 与失败准备记录尚未齐全，M03 仍为 IN_PROGRESS。桌面 GUI/跨平台核验仍待 M06。
- M03d 本地提交：46f5032。
- 2026-10-06 Codex 继续 M03e：工作区干净；Native 有界 HTTP Observation、Dormant 恢复和任务中心接线正在验证。
- M03e（DONE，CLI/离线切片）：ContractEventListener 已移除 JS 轮询/游标/日志解码。Native Observation 冻结 ABI/地址/事件签名、网络、起始区块和预算；串行 HTTP fallback（尚无 WebSocket），每轮 1..=128 区块、间隔 1..=30 秒、1..=1000 轮、最多 1000 条事件，checkpoint 512 KiB 并预留诊断空间。
- M03e：轮次在请求前消耗并提交；首次最新区块锚点在 getLogs 前提交；范围只有校验与 ABI 解码完成才推进。读取超时/错误、超限、暂停保留此前 checkpoint；重启恢复 Dormant，不自动联网。每次读取重新核对 network，续读前核对上次区块 hash，并前后核对本轮末端 hash；重组保留旧证据并要求新范围，不自动回滚或承诺 finality。
- M03e：遵循 ADR-0003，继续观察创建 source_operation_id 关联的新 Operation，继承已提交 cursor、累计事件及剩余轮次；原记录不修改。同一 source 的重复/并发继续返回同一 child，不重复启动；claim/launch 间崩溃恢复仍继承 checkpoint。
- M03e：任务中心可重建 Observation、Trace、暂停与显式继续；关闭视图仅释放订阅，新关联任务切换视图，旧响应不覆盖新状态。IPC v6 + evm-log-observation；schema v7 保留 v1–v6 records，Rust/JS 共用 observation-start fixture。ABI 解码后的凭据回显在进入 checkpoint 前拒绝，原始响应遵循现有 credential-safe evidence/artifact 策略。
- M03e 验证：最终完整 Rust 130 passed / 0 failed / 5 ignored（4 个崩溃 fixture 由父测试实际执行，live RPC 未启用）；前端完整 17 文件/44 项；fmt/clippy(-D warnings)、lint/build、Tauri check --offline --locked 通过。包含暂停/停止竞态、剩余预算/精确游标、并发继续幂等、进程崩溃、claim/launch 间恢复、读取超时与容量、事件/记录大小超限、ABI indexed 字段顺序与大整数、外来/移除/重复/畸形日志、真实 HTTP 及凭据 DB/trace/artifact 扫描。
- M03e 暂存范围：38 个明确源码/测试/fixture/进度文档路径；排除 .env、本地配置、target、dist、node_modules 和数据库。完整 staged diff、人审、allowlist/凭据模式/whitespace gate 后本地提交；不推送。构建仍有既有大 chunk 提示；无真实链或 packaged GUI 核验。
- M03e 本地提交：e94b2e9。
- 2026-10-06 Codex 继续 M03f：基线干净；准备过程建立独立读取记录，失败/取消/重启保留诊断，成功关联冻结写计划；报价、批次预检、执行前核验的 RPC 证据由 Native journal 接收。
- M03f（DONE，CLI/离线切片）：单笔/批次报价先建立独立 Read Preparation Operation 并持久化 claim，IPC 快速返回。成功关联新的不可变 Write/Batch 记录；失败、超时、取消及恢复保留准备任务，重复/并发请求不重新报价。基本 ID/端点/身份及秘密边界拒绝仍属于入站错误，不保存缺少安全上下文的输入。
- M03f：Transaction Port 的 operation-scoped evidence sink 把 quote、batch_preflight、validation、reconciliation 的身份探测与每次 RPC 方法/参数/响应/耗时/错误提交至 journal；大请求、响应、revert data 进入 Managed Artifact。共享有界 StructuredError 映射保留 code/detail/sources。读取 RPC 各有明确 timeout；每次新的读取前检查停止状态；已经发出的远程读取不可撤回，取消仍为协作式。
- M03f：准备任务只读，执行仍须确认冻结写 digest；nonce ownership / durable broadcast intent / 至多一次广播不变。准备与取消的 CAS 竞争有重读/收尾，已经确定的晚到 quote 保留并记录 CancelRace。准备中崩溃恢复 Interrupted，不自动报价；旧冻结记录/nonce/batch membership 和 dormant Observation 保留。
- M03f：任务中心可查看准备过程和失败原因，成功后以 source ID/digest 验证关联并打开冻结计划；前端显示失败任务 ID，关闭视图释放等待与订阅，不自动取消或授权。IPC v7（evm-write-preparation），schema v8 显式标记新增记录语法，保留 v1–v7。
- M03f 验证：最终完整 Rust 139 passed / 0 failed / 6 ignored（5 个崩溃 fixture 由父测试实际执行，live RPC 未启用）；前端完整 17 文件/48 项；fmt、clippy(all-targets/all-features -D warnings)、lint/build、Tauri check --offline --locked 通过。覆盖并发 request claim、失败报价重开/不重试、取消/晚到结果/容量释放、报价中进程崩溃、逐次真实 quote/validate RPC 对照、RPC 超时、完整 revert artifact、凭据碰撞及既有签名/nonce/广播/恢复回归。schema v1–v7 迁移保留记录、claim、nonce、membership 和 Observation checkpoint。
- M03f 暂存边界：37 个明确源码、测试、fixture、README 和进度文档路径；完整 staged diff 与 allowlist/秘密模式/whitespace gate 后本地保存，不推送。没有连接真实链；packaged GUI/跨平台/a11y 实机未核验，M06 尚未完成。构建仍有既有大 chunk 提示。
- M03f 本地提交：0cff39d。
- 2026-10-06 Codex 继续 M04a/M04b：基线干净；Native 会话凭据绑定 + Explorer HTTP 一起接线，避免旧 JS 查询继续取用共享明文 key。官方 Etherscan 文档确认 V2 统一 API base 与 chainid；更换旧 V1 endpoints。Solana HTTP 随后的 M04c 独立推进。
- M04a/M04b（DONE，CLI/离线切片）：Native 以 family + canonical public endpoint 绑定会话凭据，查询只返回绑定状态/不可逆指纹/revision；共享 React settings 不再持有 API key 或会话引用。公开 RPC 草稿在保存前由 Native 校验；认证部分改为 {credential} 模板，凭据由隔离输入一次性导入并清理。忘记/替换影响后续捕获；已发出的操作继续使用其冻结连接。Native 保持 128 profile / 16 KiB credential 容量，重启清空绑定。
- M04b：Explorer balance/txlist 使用独立 Port + V2 GET Adapter，chainid 只是第三方数据来源选择，不设置 observed_chain_id。请求有明确页码/1–500 rows、HTTP 字节/超时/全局并发边界；每次查询先持久化 claim，再执行。空历史与服务拒绝区分；精确数量保持十进制字符串；失败/取消/Interrupted 重建可查，不自动重试。Request/Response/Error/Timeout、耗时、安全原始证据和 artifact 进入 journal。EVM 与 Explorer 共享唯一有界 HTTP transport/credential guard；规范化数字及 hex 字节回显在持久化前拒绝。
- M04b：两个 Explorer 页面移除 JS fetch 与明文 key 参数，显示 durable ID/持续失败状态；关闭或切换链上下文释放等待、拒绝迟到结果，不取消已启动的 Native 操作；绑定失败不会被后台状态刷新清除。交易历史每次最多 500 条，Native RPC 备用视图也限制 4 个并行读取、使用精确 BigInt 区块号及 expected identity；首次失败或视图关闭后不再发出后续读取。IPC v8 增加 connection-credentials/explorer-read 与 reviewed fixtures；schema v9 标记新的 record/trace 语法，保留 v1–v8，包括 preparation/frozen link/claim。
- M04a/M04b 验证：完整 Rust 152 passed / 0 failed / 6 ignored（5 个崩溃 fixture 由父测试实际执行；live 未启用）；最后收紧校验后 Explorer/绑定/IPC fixtures 24 项复验通过。前端完整 21 文件/61 项通过；fmt/clippy(all-targets/all-features -D warnings)、lint/build、Tauri check --offline --locked 通过。包含 V2 GET 参数、精确余额、空历史/限流拒绝、非法/超量响应、取消/晚到/容量/超时、Interrupted 重建、重复请求不 HTTP、凭据替换/忘记/重启/数字及 hex 回显扫描、v1–v8 数据保留、跨语言 DTO、前端旧结果/旧状态拒绝与草稿清理。
- M04a/M04b 提交审查：57 个明确路径；所有新增文件 mode 100644，完整差异及 allowlist/whitespace/凭据模式核对后本地保存；不推送。排除 .env、本地工具配置、target、dist、node_modules、数据库和日志。构建保留既有大 chunk 提示；真实 API/链、packaged GUI/跨平台/a11y 未核验，M06 尚未完成。
- V2 接口依据：[官方介绍](https://docs.etherscan.io/introduction)、[balance](https://docs.etherscan.io/api-reference/endpoint/balance)、[txlist](https://docs.etherscan.io/api-reference/endpoint/txlist)。离线桩仅验证协议与本地行为；链支持/套餐/服务可用性由实际第三方错误显式返回，不猜测成功或自动重试。
- M04a/M04b 本地提交：3cc76cc。
- 2026-10-06 Codex 开始 M04c：基线干净；独立 Solana 只读批次，固定地址/资产/expected genesis/commitment，Native 串行 mint 核验后有界地址读取，拒绝未知 program 和缺失精度，保留 slot 与第三方 RPC 证据；替代 JS Connection/队列。
- M04c（DONE，CLI/离线切片）：独立 Solana Domain/Port/HTTP Adapter，不使用 EVM chain ID、nonce 或 receipt。固定 1..=50 地址、SOL 或单 mint、完整 expected genesis、confirmed commitment 和 1..=8 并发；父/子 records 与 request claims 原子保存。SPL/Token-2022 先完成独立 mint Operation，再读取账户；未知 owner program、缺失 decimals、未初始化 mint 不默认成功/零精度。每个子项读取前核对 genesis；账户 mint/owner/program/decimals/状态、重复、slot 倒退与最多 1000 token accounts 均有校验。
- M04c：lamports/slot 原始 u64 不经 JS Number；每个 SPL amount 有 u64 上限，有界账户总和用 u128，IPC 用精确十进制字符串。minContextSlot 继承已核验 mint slot；各行保留独立 slot，结果不宣称原子快照；Token-2022 只读取公开 amount，不推断可转出/隐藏余额。全过程请求/响应/耗时/错误/真实网络身份在 Trace，超阈值安全正文进入 artifact。
- M04c：Native 全局容量原子预留、有界队列、逐次 timeout、协作取消/晚到确定结果；停止/重启不重跑，mint 失败不继续账户请求。schema v10 保留 v1–v9、Explorer/准备/观察/nonce/membership；IPC v9 的 solana-read-batch 与 shared fixture 已接。会话凭据按 solana_rpc family 自动捕获，base58/hex/数字回显在记录前拒绝，编码后的凭据误入公开地址也在 claim 前拒绝。
- M04c：SolanaBalanceChecker 删除 JS Connection、SDK 校验/精度/队列，改为 Native 固定查询和持续失败；任务中心重建批次/元数据/精确结果、取消、Trace 与 CSV。切页签释放订阅和隔离凭据输入；迟到启动回复不覆盖新视图。旧 providerFactory/balanceService 已删除；@solana/web3.js 暂留给 M05 的旧虚荣地址入口。bs58 0.5.1 只是声明已有传递依赖，两个 Rust lock 仅增加 Engine dependency 引用，无版本升级。
- M04c 验证：完整 Rust 169 passed / 0 failed / 7 ignored（6 个崩溃 fixture 由父测试实际执行，live 未启用）；前端完整 24 文件/69 项通过。fmt/clippy(all-targets/all-features -D warnings)、lint/build、Tauri check --offline --locked 通过。包含实际 SOL u64、两种 token program、u128 总和、外来/重复/缺失/畸形/超量/旧 slot 拒绝、genesis 不符与缺失精度不猜测、并发/容量/超时/取消/晚到、真实进程崩溃和 claim/launch 恢复、RPC/DB/trace/artifact 秘密扫描、v9 数据迁移、golden DTO、旧 snapshot 拒绝、页签清理和入站失败持久展示。
- 协议依据：[getGenesisHash](https://solana.com/docs/rpc/http/getgenesishash)、[getBalance](https://solana.com/docs/rpc/http/getbalance)、[getAccountInfo](https://solana.com/docs/rpc/http/getaccountinfo)、[getTokenAccountsByOwner](https://solana.com/docs/rpc/http/gettokenaccountsbyowner)。内置完整 genesis 取自 [Anza SDK ClusterType](https://github.com/anza-xyz/solana-sdk/blob/master/cluster-type/src/lib.rs)，只是预期值；实际 RPC 身份不同会显式失败，不自动接受重置或猜测网络。任意本地/私有 RPC 可显式填入 expected genesis。
- M04c 提交边界：52 个明确源码/测试/fixture/清理/进度路径；新增文件 mode 100644。完整 diff、人审、allowlist/秘密模式/whitespace gate 后本地保存，不推送；排除 .env、本地配置、target、dist、node_modules、数据库和日志。
- M04 CLI/离线完成，只覆盖现有 Explorer 与 Solana 余额入口；不等同于 Solana 观察/交易/签名能力全部实现，也没有真实链、packaged GUI/跨平台/a11y 核验。既有大 chunk 提示保留。整体仍 IN_PROGRESS；M05 READY，下一精确动作：审计并移除初期工作台不包含的旧密钥/虚荣地址入口，清理 JS 链/密钥 SDK 权威调用与无用依赖。M06 CI/平台验证仍待后续。

- M04c 本地提交：eec1529。
- M05a（DONE，CLI/离线切片）：依据 ADR-0010/0006，删除 EVM 钱包创建/恢复、批量密钥生成/派生/导入工具及 Solana 虚荣地址/Secret Key 导出入口和 WalletManager。工作台没有独立钱包管理区；转账保留 Native 会话身份、固定计划、确认和持久化生命周期。导航/默认页签/中英文说明/README 同步，首页移除伪造钱包与今日交易计数和未验证的节点就绪状态。
- M05a：删除无调用方 useStagedTask、BatchTaskWorkbench、StageActionBar、TaskResultTable 和 JS 队列；输入拆行及公开结果 CSV 只作为 presentation helper 保留。删除 @solana/web3.js、bip39 及孤立 Solana overrides，lockfile 移除 50 个包，无新增包/保留版本升级；ms/tslib 的 dev/optional 标记随依赖图收敛。
- M05a 验证：前端完整 24 文件/69 项通过，lint/build 通过（4818 modules，JS 主包 1190.39 kB，既有 >500 kB chunk 和 Browserslist 数据提示保留）；本次没有 Rust 代码/IPC/schema 变更，不重复声称 Rust 新验收。新文件 0644；明确路径暂存，完整 diff/allowlist/秘密模式/whitespace 审查，排除 .env、依赖、构建目录、数据库及本地文档配置。
- 当前最后已验证：M05a，本地提交 246b099。2026-10-06 Codex 在干净基线上开始 M05b：把 ethers ABI 描述/协议校验与单位逻辑迁到 Native，处理 React RPC 历史扫描的调度旁路，再移除 ethers。M06 CI/packaged GUI/跨平台/a11y 未完成。

- M05b（DONE，CLI/离线切片）：ABI function/event 描述改为 Native 同一 Alloy parser，保留重载、tuple 数组、mutability、indexed/anonymous；输入/输出各 256 KiB、最多 256 entries、64 顶层参数，raw JSON depth 32/human tuple depth 16，重复签名和未知类型显式失败。React 只保留草稿与异步视图；改 ABI 隐藏旧方法/清空事件选择、取消 timer/拒绝迟到回复，解析失败持续展示。
- M05b：Wei/Gwei/Ether 转换复用 Native 交易准备的精确 uint256 amount parser，不使用 Number/浮点舍入；无网络/凭据/持久化/交易授权。React 保留用户输入，转换中或失败清除旧派生值；复制控件可键盘操作。IPC v10（evm-draft-tools），schema 仍 v10，因为本地草稿工具不改变持久化记录语法；Rust/JS 共用 evm-draft-tools fixture。
- M05b：依据 ADR-0006，移除把区块预算误当交易条数的 React RPC 历史扫描，保留 Native Explorer 的 1..=500 条有界历史 Operation、失败/任务 ID 与切链后的迟到结果拒绝；地址由 Native 校验，UI 日志不保存未验证地址草稿。清除 abiService、ethers 及其 10 个孤立包，lockfile 没有新增/保留包版本或元数据变更；余额/历史的精确数量仅复用现有展示 formatter。
- M05c 审计待办：MultiChainGasBoard 仍有 JS 自动刷新/多链 fan-out、未提供 expected network、gasPrice 冒充 maxFee；EthereumBasicData 同样遗漏 expected network，Number 转换可能损失精度，gasLimit 错标为 Gwei，失败只 toast/旧结果保留。需在 Native 能力边界内收尾网络核验、有界执行/刷新、精确类型和持续失败/视图清理；也核对其他切链后的异步视图。因此 M05 仍 IN_PROGRESS，M06 不解锁。
- M05b 验证：完整 Rust 175 passed / 0 failed / 7 ignored（6 个 crash fixtures 仍由父测试实际执行，live RPC 未启用）；新增 6 项验证重载/tuple/indexing/mutability、uint 别名与实际 selector 一致、输入/输出独立边界、非法类型/重复签名拒绝、最大 uint256 精确往返与过量精度不舍入。前端完整 27 文件/75 项，最后 npm test -- --maxWorkers=2 全量通过；最初与 Rust 编译并行的默认 worker run 遇到 fork 启动超时，新增历史页 2 项单独通过后限并发复验，无逻辑失败。fmt/clippy(all-targets/all-features -D warnings)/lint/build/Tauri check --offline --locked 通过。
- M05b 提交边界：40 个明确源码/测试/fixture/依赖清理/进度文档路径；新文件 mode 100644。完整 diff、人审与 allowlist/秘密模式/whitespace gate；不提交 .env、node_modules、target、dist、数据库、日志和本地配置。主 JS 1125.06 kB，仍有既有 >500 kB chunk/Browserslist 数据提示；无真实链或 packaged GUI/跨平台实机核验。
- 当前最后已验证：M05b。M05 维持 IN_PROGRESS，下一精确动作：M05c 收尾 Gas/链数据页的自动刷新/JS fan-out、Native 网络核验、精确数量与 gasLimit 单位、持续失败和切链/关闭后的视图清理。M06 CI 与平台验收尚未开始。

- M05b 本地提交：ec03f1d。2026-10-06 Codex：用户授权完成 M05 所有剩余部分；基线干净。开始 M05c Native 固定网络/Gas 与账户读取组，随后 M05d 完整异步视图/秘密控件/旧边界审计并完成 M05 验收。不跳到 M06 或声明平台已验证。

- 2026-10-07 M05c（DONE，CLI/离线切片）：复用现有 Read Batch/Finite 引擎，新增固定 network_data（最新区块/Gas/优先费 3 子项）及 account_inspection（余额/交易次数 2 子项）。同一网络、不可变父/子记录，Native 有界调度、逐项网络核验、timeout/取消/恢复/请求 claim 和 Trace/artifact 继续由原 owner 管理；失败没有自动重试。UI 每次显式启动、串行上限 1，不再自动联网、无限轮询或拼接多链 RPC。
- M05c：新增 DiagnosticRead/diagnostic result 与 typed DTO。Rust 在成功落盘前验证必填区块字段、32 字节 hash、交易 hash 数组上限 10000、uint256 数量；数量保持精确字符串，gasLimit 用 gas、价格分别给出 Gwei/Wei，不用 gasPrice 冒充交易 maxFee，不猜缺失值/不吞优先费失败。各子请求独立，不宣称原子快照；父/子/错误/已核验网络可在任务中心重建。
- M05c：协议 v11（evm-diagnostics），schema v11 显式标记新计划/结果语法；v1–v10 旧记录、claim、nonce、membership、Observation 与准备关联保留。共享 diagnostic-start fixture 由 Rust/JS 验证。删除 MultiChainGasBoard 的 JS fan-out/自动循环，Gas 入口复用所选链固定查询；账户入口也删除 JS 两次启动/拼接与零值回退。
- M05c 验证：完整 Rust 182 passed / 0 failed / 7 ignored（6 个 crash fixtures 由父测试实际执行）；诊断 5 项实际 HTTP 验证精确量值/大网络 ID/参数 false、畸形/不支持/错误网络、取消后不发排队请求、重开/replay 不重发、已知凭据数字碰撞及 DB/Trace/artifact 扫描。schema v10 和既有迁移回归通过；fmt/clippy(all-targets/all-features -D warnings)/Tauri check 通过。当前工作区前端 32 文件/85 项、lint/build 通过；界面最终收尾另存 M05d。
- 当前最后已验证：M05c。M05d 在同一授权会话内继续完成旧合约余额入口、视图/签名草稿清理、统一状态标签与构建环境入口关闭；M05 尚不标 DONE，M06 不提前执行。全部检查只用离线/loopback，packaged GUI/跨平台/a11y 尚待 M06。

- M05c 本地提交：027ae44，44 个明确路径经完整 diff/allowlist/秘密模式/whitespace 审查保存。
- 2026-10-07 M05d（DONE，CLI/离线验收）：页签隐藏销毁视图；转账/批量转账/合约交互/事件观察/余额/Explorer 在切链或换 RPC 后释放旧视图、清空派生结果并拒绝迟到回复。写计划视图切换按 operation ID 清理；任务中心取消回复也受视图生命周期约束。关闭页面不撤销已授权 Native 执行，记录仍可从任务中心重建。
- M05d：签名草稿一次导入后立即清空，clear callback 稳定；切链清草稿，准备期间禁止修改/显示/复制，输入替换草稿时隐藏旧计划确认。任务中心状态只作统一展示映射，执行判断仍使用 Native 原状态；合约读取缺失结果显式失败，空字符串有明确展示；Explorer 时间只在精确 Date 范围内转 Number，超范围保留原始 Unix 秒。
- M05d：删除手动解析 ABI、把任意合约结果猜作 ETH/18 位的旧合约余额页；通用 Native 合约交互和固定代币余额批次保留。清除已无调用方的钱包、加密持久化和自动刷新文案。前端移除 RPC 构建环境覆盖，Vite envDir=false/envPrefix=[]，公开 RPC 由运行时设置提供，凭据绑定 Native 会话；.env.example 仅说明，无环境值，磁盘 .env 保留且不读取/提交。Tauri binary root 增加 forbid(unsafe_code)。
- M05 最终验证：完整 Rust 182 passed / 0 failed / 7 ignored（6 个 crash fixtures 由父测试实际执行，live RPC 未启用）；完整前端 32 文件/85 项（maxWorkers=2）通过。engine/Tauri fmt、engine clippy(all-targets/all-features -D warnings)、Tauri check --offline --locked、前端 lint/build 全部通过。合成 VITE 秘密哨兵构建后扫描 4 个产物无匹配；JS 主包 1105.86 kB，既有 >500 kB chunk/Browserslist 数据提示保留。全部链/外部数据验证仅离线 mock/loopback。
- M05d 提交边界：29 个明确源码/测试/模板/进度文档路径，新文件 100644；完整 diff 与精确 allowlist/秘密模式/whitespace gate 后本地保存。排除实际 .env、本地工具配置、node_modules、target、dist、数据库及日志，不推送。

### M05 最终验收与接力

- [x] JS 链/密钥 SDK 权威执行与依赖已移除；初期范围外的旧密钥/虚荣地址/多身份归集入口依 ADR 移除。
- [x] ABI/单位、固定网络/Gas/账户读取由 Native 校验与执行；UI 没有链请求队列或自动无限刷新，结果精确且失败可重建。
- [x] 用户可见失败/待确认状态、视图订阅/迟到回复和签名草稿清理完成 CLI/离线验证；构建环境不注入凭据。

当前最后已验证：M05a–M05d 全部完成，M05 DONE；整体迁移仍 IN_PROGRESS。下一精确动作：开始 M06，将 Rust/前端 gates 纳入 CI，准备并执行桌面打包/IPC、恢复/秘密扫描与平台/a11y 核验。Windows/Linux 实机与 macOS build-only 尚无本轮证据；未核验时 M06 不得标 DONE。

---

# 历史阶段图（SUPERSEDED，2026-10-06）

状态：`SUPERSEDED`
计划前沿：Phase 01 详细可执行；Phase 02 以后只定义依赖和出口，等待原型证据后展开。

本文件是唯一阶段状态表。阶段任务书不得自行改变阶段顺序；发现新依赖时先更新本图。

## 总览

| 阶段 | 状态 | 依赖 | 主要产物 |
|---|---|---|---|
| P00 架构边界收敛 | `DONE` | — | ADR、术语、Native Core 架构图、候选目录 |
| P01 Foundation Prototype | `VERIFYING` | P00 | 隔离的读取/恢复/诊断垂直原型与证据；非 GUI 整改完成，等待平台补验 |
| P02 基础决策冻结 | `BLOCKED` | P01 | Finite 状态机、威胁模型、依赖与 Interface 结论 |
| P03 Write Lifecycle Prototype | `BLOCKED` | P02 | 写入唯一性、崩溃注入、reconcile 证据 |
| P04 Interaction Layout Prototype | `BLOCKED` | P02 | 三种布局、场景对比和选型证据 |
| P05 生产结构与质量门槛冻结 | `BLOCKED` | P03, P04 | 正式模块、schema、IPC、迁移切片和 gates |
| P06 EVM Inspection 生产切片 | `BLOCKED` | P05 | 首个替代 Legacy Feature 的完整生产路径 |
| P07 EVM Write 生产切片 | `BLOCKED` | P06 | Transaction/Contract write 完整生命周期 |
| P08 Batch 与 Observation | `BLOCKED` | P07 | 有界批处理与观察能力 |
| P09 Solana Read | `BLOCKED` | P08 | 独立语义的 Solana 读取能力 |
| P10 收尾与平台核验 | `BLOCKED` | P09 | Legacy 删除、打包核验、恢复演练 |

## #P00：架构边界收敛

Blocked by: —
Type: Discuss
Status: `DONE`

### 结果

B01–B16、ADR-0001 至 ADR-0015、规范术语、当前产品审计和候选仓库结构已经形成。候选结构仍需原型验证，不能按 `DONE` 理解为生产结构已冻结。

## #P01：Foundation Prototype

Blocked by: #P00
Type: Prototype
Status: `VERIFYING`

### 问题

一个隔离的 Rust Native Core + Tauri + React 只读垂直切片，能否证明 Finite Operation、durable record、request idempotency、Diagnostic Trace、取消、重启、migration、Managed Artifact 和事件丢失重建？

### 完成条件

按 [phase-01-foundation.md](phase-01-foundation.md) 完成全部强制检查及 §12 审计整改，给出真实与 fake adapter 证据，并明确记录候选结构中需要保留、改变或继续观察的 seam。

## #P02：基础决策冻结

Blocked by: #P01
Type: Discuss + Research
Status: `BLOCKED`

### 问题

结合 P01 证据，能否完成架构 ticket #10–#13 和 #16 的读取侧结论：精确 Finite 状态机、威胁边界、生产依赖候选、Engine/IPC Interface 和持久化规则？

### 出口

更新既有 architecture tickets；形成 P03/P04 可依赖的稳定接口约束。不得直接创建生产 crates。

## #P03：Write Lifecycle Prototype

Blocked by: #P02
Type: Prototype
Status: `BLOCKED`

### 问题

在 fake adapter 与隔离本地开发链中，prepare、simulate、freeze、sign、broadcast、crash recovery 和 reconcile 能否保证一个执行意图只产生一个 Write Operation 且最多广播一次？

### 出口

覆盖 broadcast intent 前后故障注入、重复 IPC、响应丢失、重启 reconcile、秘密扫描和禁止自动 rebroadcast。

## #P04：Interaction Layout Prototype

Blocked by: #P02
Type: Prototype
Status: `BLOCKED`

### 问题

哪一种布局能同时表达 Capability-first、多个 dormant Chain Sessions、Operation Center、确认策略、Diagnostic Trace、Batch 与 Observation，而不让 Operator 先学习内部状态机？

### 出口

同一路由提供至少三种实质不同布局，使用 architecture ticket #14 的统一场景对比，并记录选型矩阵。

## #P05：生产结构与质量门槛冻结

Blocked by: #P03, #P04
Type: Discuss
Status: `BLOCKED`

### 问题

原型证据是否足够冻结 production crates、依赖方向、schema、IPC DTO、质量 gates 和垂直迁移切片？

### 出口

完成 architecture tickets #17–#20；只有此阶段完成才允许创建正式根 Cargo workspace。

## #P06：EVM Inspection 生产切片

Blocked by: #P05
Type: Implementation
Status: `BLOCKED`

### 目标

实现 Connection/Chain Inspector、EVM account/block/transaction/receipt/log 的首个生产垂直切片，并在通过 gate 后删除对应 Legacy 实现。

## #P07：EVM Write 生产切片

Blocked by: #P06
Type: Implementation
Status: `BLOCKED`

### 目标

交付 Transaction Lab 与 Contract Lab 写入路径，包含 Session Identity、Prepared Plan、Guarded/Unrestricted、broadcast uniqueness 与 reconcile。

## #P08：Batch 与 Observation

Blocked by: #P07
Type: Implementation
Status: `BLOCKED`

### 目标

交付单 Chain Session/Protocol Family 的有界 Batch，以及可停止、可继续、可恢复为 dormant 的 Observation。

## #P09：Solana Read

Blocked by: #P08
Type: Implementation
Status: `BLOCKED`

### 目标

在不强迫 EVM 对称的前提下交付 Solana connection、accounts、SOL/SPL/Token-2022、slot/block/transaction/confirmation 与有界 observation。

## #P10：收尾与平台核验

Blocked by: #P09
Type: Verification
Status: `BLOCKED`

### 目标

移除被替代的 Legacy 代码和临时迁移开关，完成数据恢复演练、Windows/Linux packaged runtime 核验及 macOS Build-Only 检查。
