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

### 本轮分析与补充收尾（2026-11-28）

- 用户确认后续以合约与链调试为主线：连接、RPC Console、合约读写与诊断证据；批量功能继续维护。用户强调前端体验应谨慎推进，关键点击顺序、上下文切换和字段展示先讨论，避免扩大页面与交互复杂度。
- 基线复验（含既有未提交 ABI Codec）：Rust 187 passed / 0 failed / 7 ignored，前端 34 文件 / 93 passed；engine fmt/clippy、Tauri check、前端 lint/build、diff --check 通过。7 ignored 中 6 个为父测试调用的崩溃 fixture，真实 RPC 未启用。沙箱本地 socket 限制导致初次 Rust 测试失败，允许回环通信后全量通过；Vitest 沙箱运行无进展，停止后在沙箱外复验通过。生产主 JS 1095.26 kB，仍有大 chunk 提示。
- 主执行者 Codex 负责接口审查、桌面接线、方向讨论与最终验收；用户授权两名并行执行者。Artifact 执行者补 Native 按 Operation 归属校验、完整性校验、有界分页读取与 IPC；身份执行者补三个现有写入口的显式“忘记签名身份”与异步生命周期检查。禁止用页面卸载自动撤销代替正确的交易执行语义。
- [x] Managed Artifact：补齐 Rust → Tauri → JS → 任务中心完整证据查看。读取前校验 Operation 归属，完整 hash/大小校验后按字节分页，UTF-8 保持字符边界，二进制显式 hex；单页最多 32 KiB、最多两项并发、10 秒等待上限。页面显式展开、翻页、错误重读，收起/切换上下文后拒绝迟到回复；不开放任意文件路径。Rust 新增 9 项、IPC 3 项、证据组件/任务中心 11 项通过。
- [x] Session Identity：转账、批量转账、合约写入增加“忘记签名身份”，清空本地签名草稿与确认视图，失败保留身份引用并可重试；卸载不自动清理共享身份。三个准备入口增加同步重复点击保护。前端 13 项、Native 3 项回归通过，覆盖旧计划失效、授权后校验期间忘记使签名前失败且零广播、已提交交易继续 reconcile 且不重广播。已开始签名的交易仍可能提交；本地忘记不代表链上撤销。
- [ ] EIP-7702：用户新增账户委托验证、撤销等需求，并确认第一版账户自己付 Gas，代付后续再做。验证先按指定网络的当前委托状态、目标及读取证据理解；链上撤销与“忘记签名身份”分别命名和建模。用户已确认接在现有账户查询旁的“账户委托”小面板，保留导航；修改账户或网络时立即清空旧查询结果、使旧撤销确认失效。尚未实现或执行链上操作。
- 7702 设计约束（依据已读取官方 EIP-7702）：Native 识别完整 delegation indicator，不把普通合约代码判为7702；自付场景必须分别固定外层交易 nonce 与授权 nonce，授权绑定当前 chain ID；冻结授权目标为零地址、无资产转移意图。交易回执与委托清除核验分别留证，因为授权处理先于执行且执行回滚不会撤回已处理的委托变更。支持性错误、余额不足、nonce变化、委托变化和超时均需明确状态，禁止自动重广播。
- 交互验收场景：查询中改账户/网络不显示旧结果；准备中不能重复产生任务；确认只针对当前固定计划；修改相关草稿后旧确认失效；广播后切页不停止Native生命周期；回到任务中心可核对回执和委托状态。默认只展示账户/网络/委托状态及目标/读取区块/费用，协议原文与细节按需展开。
- M06 仍 READY。上述 CLI 检查不代表 CI 已接 Rust，也不替代 Windows/Linux packaged IPC、恢复与 a11y 核验；macOS 仍缺本轮 build-only 证据。
- 尚未完成的工作：CI/verify:ci 只有前端检查；前端仍为 JS/JSX，strict TypeScript 尚未落实；既有架构目标中的可恢复 Chain Session、复用 Contract Target、任意方法 RPC Console、全局 Safety Policy、自定义网络身份接入仍需切片。当前 RpcReadMethod 是白名单，替换 RPC URL 仍沿用内置网络身份；这些不应被“页面已迁移”掩盖。
- 用户要求本轮在获得可运行版本后停止，由用户检查改动。收口范围为完整证据查看、签名身份忘记入口及对应交互回归；7702、CI 与导航/版式扩展留待下一轮，不继续派发实现。
- 集成验收：Rust 全量 199 passed / 0 failed / 7 ignored；前端完整 38 文件 / 113 passed。engine/Tauri fmt、engine clippy(all-targets/all-features -D warnings)、前端 lint、Vite 生产构建、diff --check 通过；主 JS 1101.90 kB，仍有既有 chunk-size 提示。`cargo build --manifest-path src-tauri/Cargo.toml --offline --locked --features custom-protocol` 通过，生成包含当前前端资源的 `src-tauri/target/debug/blockchainkit` 本机桌面调试版，尚未做 GUI 人工点击核验。前端全仓扫描命令两次在 180/300 秒达到时限无结论，改用 `--dir src --maxWorkers=2` 后完整覆盖已核实的全部 38 个前端测试文件，102.33 秒通过；没有删减测试。原始日志在 `/tmp/blockchainkit-integrated-*`，其中全量前端结果为 `frontend-src.log`，桌面构建为 `desktop-build.log`。
- 最后已验证位置：两项补齐完成集成验收，本机桌面调试版已生成，两个执行者均停止编辑。下一精确动作：等待用户试用当前版本，依据具体页面和点击顺序反馈再调整；本轮不推进 7702 实现。

### 7702 Native 能力与前端收敛（2026-11-28，继续授权）

- 用户已启动上一版本并反馈问题不大，授权后端与前端并行推进：Codex 及两名执行者负责后端功能；前端外援完成分析后，用户进一步授权依据报告收敛共享框架与工具交互。
- 主执行者负责生命周期、双 nonce 原子占用、schema/IPC 接线与最终验收；读取执行者负责固定区块的委托识别与证据；写入执行者负责自付 Gas 撤销的协议校验、type-4 签名、RPC 后态核对。保留所有既有未提交改动，不做 Git 写操作，不访问真实链或发送交易。
- 前端新增授权：依据外援分析收敛共享框架。先处理会话控件折叠、统一复制/状态、文案降噪，再去除重复标题与入口、连接任务编号。保持账户/网络切换立即清空、显式广播及已有导航。首页移除静态口号；因缺少全局签名身份查询，不虚构会话状态卡。
- [x] 委托查询：复用持久化 Finite Operation，精确识别 23 字节 `ef0100 + address`；空代码、委托、其他代码分别返回，带账户、区块 number/hash 及 RPC 证据，检查重组、取消/超时和凭据回显（包括解码后的派生值）。
- [x] 委托撤销：独立单笔意图，账户必须为付款签名身份；绑定非零 chain ID，零目标授权，外层 nonce N / 授权 nonce N+1，准备只读，确认后重新核对 pending nonce/委托并签名，至多广播一次；不接入批量或代付。固定 46000 intrinsic gas，仅声明协议基础 Gas，不声称完成 type-4 模拟或目标链支持探测。
- [x] 核对结果：交易执行回执和指定回执区块的委托后态分别保留；执行回滚但账户代码已清空时，仍分别展示执行失败与委托清除。读取后态失败保留部分回执和待核对状态，允许显式再次核对；同一操作并发核对被拒绝。结果不宣称目标安全或交易级因果证明。
- [x] Storage/IPC：schema 12 将连续两个 nonce claim 与广播意图原子提交，冲突/越界整体回滚，11→12 迁移保留既有记录、证据和 nonce。IPC 12 声明 `evm-delegation` / `evm-delegation-revocation`；旧交易计划省略可选 revocation 字段，保持既有 digest 和结果结构。
- 前端接口交接：`startDelegationInspection({ endpoint, expectedNetwork, address, requestId, ... })` 复用账户查询；`prepareDelegationRevocation({ account, expectedDelegate, ...request }, options)` 只返回待确认计划，仍通过既有显式 execute/reconcile 流程执行。查询结果使用 `result.delegation`，核对结果使用 `result.revocation`，其中 `execution_success`、`delegation`、`verification_error` 独立展示；大整数保持十进制字符串。可对照 `fixtures/ipc/delegation-*.json`。
- 已知保守边界：双 nonce claim 不自动释放。若节点跳过授权而只消耗外层 N，本地 N+1 仍保留占用，后续使用可能返回 NonceConflict；本轮没有加入释放/重试流程。
- [x] 共享前端：签名身份和连接凭据在就绪时折叠为状态行，统一复制反馈、Segmented 和短状态标签；裁剪重复说明，数据语义移入技术详情，表单错误不再重复 toast/界面日志。更换身份立即使计划失效，取消不恢复；账户/网络变化清空结果；准备/确认有同步防重复点击保护，Enter 不触发广播。
- [x] 壳层与任务：Topbar 保留唯一页标题，侧栏只做导航；默认网络使用快速切换浮层，完整设置独立入口。任务编号可直达持久化任务及对应记录，处理迟到查询与 sequence 顺序；移除取自旧界面日志的误导性红点。首页移除静态安全口号与重复抽屉入口，不虚构缺少权威 API 的全局身份卡。
- [ ] 后续小切片：将账户旁的 7702 查询/撤销专用面板接入上述 Native 接口；CSV 导入、交易历史紧凑筛选栏、全量 i18n 旧文案整理及真正的全局会话概览尚未实现。本轮先交付共享框架与后端能力，保留现有导航。
- 集成验收：Rust 全量 234 passed / 0 failed / 7 ignored（6 个崩溃子进程 fixture 由父测试执行，1 个真实 RPC 测试未启用）。前端完整 40 文件 / 120 passed；追加确认防重与撤销结果分开展示后，相关 5 文件 / 26 passed；最后签名控件文案调整后，2 文件 / 12 passed。engine/Tauri fmt、engine clippy(all-targets/all-features -D warnings)、前端 lint、diff --check 通过。
- 最后两份前端测试的 fork worker 曾两次启动超时，未执行到测试；Vite 编译完成后，保持同一测试与断言、改用 `--maxWorkers=1 --pool=threads`，14.88 秒通过。未修改超时门槛、删除测试或放宽断言。
- 最终 Vite 生产构建通过，主 JS 1091.30 kB，保留既有大 chunk 提示。浏览器使用合成 IPC 验收：1440px/900px 无页面横向溢出；普通页唯一标题；已绑定凭据隐藏输入；签名就绪为单行、隐藏私钥输入，更换后取消不恢复确认；默认 EVM/Solana 快捷切换可打开。只调用合成 import/prepare，未访问真实链或发送交易。临时浏览器和预览服务已关闭。
- 桌面 `custom-protocol` 调试构建通过；最终前端生成后的增量构建也已通过，`src-tauri/target/debug/blockchainkit` 已包含最后的内嵌资源。验收日志：`/tmp/blockchainkit-final-rust.log`、`/tmp/blockchainkit-ui-tests-final.log`、`/tmp/blockchainkit-ui-targeted.log`、`/tmp/blockchainkit-ui-signer-threads.log`、`/tmp/blockchainkit-final-vite.log`、`/tmp/blockchainkit-final-desktop-assets.log`，浏览器记录为 `/tmp/blockchainkit-ui-{visual,interactions}-final.log`。
- 本轮停止点：两个后端执行者均已冻结代码，主执行者已完成集成验收并生成可运行版本，等待用户检查前端体验；不继续扩展面板或调整导航。
- M06 仍 READY。当前能力离线验收不替代 packaged/跨平台质量门槛；完成后向前端外援提供已有文档中的接口与状态约定。

### 前端审查收尾（2026-11-28）

- A 类修补完成：首页欢迎标题降为 h2，只保留 Topbar 的 h1；修正文案空格并清理日常计划/批次文案中的“固定”；批量结果的签名地址、接收地址、交易哈希统一可复制完整值。
- B 类收尾完成：移除无写入方的界面日志 Tab、TaskLogContext、Provider、旧测试 mock 和对应死文案；任务中心直接展示持久化任务。RPC 检测与账户查询分开管理取消、忙碌与错误状态，修改账户只清空账户结果，切换链/RPC 同时使检测失效；旧请求仍不得回填。
- 网络浮层选择 EVM/Solana 后自动关闭，底部“配置自定义 RPC”关闭浮层并打开完整设置。移除 package.json 与 lock 根节点的 @ant-design/icons 直接依赖；AntD 仍间接依赖它，因此没有从锁文件中删除实际传递依赖条目。
- 验收：前端 40 文件 / 126 项全部通过（新增 4 项账户/RPC 生命周期回归），lint、diff --check、Vite 构建通过；主 JS 1089.26 kB，既有 chunk-size 提示保留。真实浏览器使用合成 IPC 验证唯一 h1、两种网络选择后关闭、配置入口、地址编辑保留检测结果、无空日志 Tab 和批量完整值复制，0 console/page error；测试脚本等待浮层动画结束再点击，不修改应用行为。桌面 custom-protocol 增量构建通过，`src-tauri/target/debug/blockchainkit` 已更新。本轮未修改 Rust，也未执行真实链操作。
- 日志：`/tmp/blockchainkit-review-{tests,lint,vite,desktop}.log`、`/tmp/blockchainkit-review-browser-result.log`。继续保持可运行版本供用户检查，未扩展到新的工具功能。

### Codec Scratchpad 扩展（2026-10-07）

> 2026-10-07 用户授权的 Codec Scratchpad 扩展：新增「批量与工具 → ABI 编解码」独立页面与首页入口，支持 Cast 风格签名、手动参数行新增/删除/排序、calldata/纯参数/返回值三种格式，以及 Encode ↔ Decode 编辑转换。Rust / Alloy 负责解析、类型校验、selector 核对与编解码；React 只维护草稿和展示，输入变更清除旧结果并拒绝迟到回复。参数整数保持精确字符串，嵌套 tuple/数组和转义字符串可往返；本地工具不联网、不签名、不创建 Operation。新增能力通过 IPC v11 的 `evm-abi-codec` capability 显式声明，不改变已有 DTO 或数据库语法。
>
> 验证：Rust 全量 187 passed / 0 failed / 7 ignored（crash fixtures 由父测试执行，live RPC 未启用）、fmt、clippy(all-targets/all-features -D warnings)、Tauri check --offline --locked 和前端 lint 通过；页面交互 5 项及初版 IPC 边界 2 项通过。能力检查追加测试和 App 导航测试扩展后的完整前端回归、生产构建仍待执行确认：扩展权限自动审核多次返回 `The automatic permission approval review did not finish before its deadline`；沙箱内执行长时间无进展后停止。沙箱 Rust RPC 测试曾因本地 socket 的 `Operation not permitted` 失败，扩展权限下已全量通过。未执行 packaged GUI/平台核验，M06 状态不变。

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


### 链数据、Base64 与桌面体验（2026-11-28）

- 用户确认滚动阻滞涉及桌面多个页面；交易池首版先观察新增哈希，按需查明细。新增通用 Base64 解码；Cast 可视化需另行商讨，本轮不实现。
- 滚动诊断：使用本机 GTK/WebKit 4.1、1000×600 窗口与生产资源，固定 300 帧往返滚动。原页面 P95 39–42 ms、React 提交 0；移除 blur/sticky/自定义滚动条或强制主区域合成均未改善。仅取消滚动区卡片阴影后，两次对照 P95 17 ms。正式只移除 Dashboard 卡片及共享 FormPanel/ResultPanel 的 shadow-sm，保留边框、布局与交互；最终生产资源无样式注入复测 P95 17 ms、299 帧无 >33 ms。此证据针对本机 WebKit 程序化滚动，仍需用户触控板/鼠标实感复核，不推论所有平台或页面瓶颈相同。
- 主题：启动恢复界面偏好并同步 Tauri 应用/窗口明暗主题；快速切换序列化为最终选择，同步失败在主题按钮就地提示。保留系统装饰，Linux/macOS 应用级颜色由桌面主题决定，不能保证标题栏与网页色值完全相同；窗口初建至交互层启动之间仍可能短暂呈现系统偏好。
- Base64：新增现有工具导航入口，Rust 本地严格标准字母表解码，允许 ASCII 空白，要求必要补位与合法尾部位；原始输入 96 KiB、输出 64 KiB。有 UTF-8 文本或二进制 hex 两种展示及统一复制，不联网、不记 Operation；输入变化清空旧结果并拒绝迟到回复。
- 链数据沿用双栏框架，以“网络 / 交易 / 交易池”切换。交易查询复用 Finite Operation，保留 tx/receipt 原始证据与一致性校验；未找到、待打包、已入块区分，回执成功/失败/未知独立展示，整数保留十进制字符串。
- 交易池使用 HTTP eth_newPendingTransactionFilter / eth_getFilterChanges / eth_uninstallFilter，仅代表当前节点新增可见哈希，不是全网完整交易池。默认 60 秒 / 200 条 / 3 秒轮询，Native 上限 1 小时 / 1000 条 / 1–30 秒间隔，响应最多 4096 个哈希、checkpoint 256 KiB；显式启动、停止、预算结束，去重后分页展示。创建 filter 前及每轮读取前核验网络，变化后保留已提交哈希并停止。节点不支持明确失败，不静默切换协议；释放未确认保留 cleanup_error 与 filter_cleanup=uncertain。
- 监听退出页面后仍按预算运行；重启休眠，继续创建关联 Operation/新 filter，继承已记录哈希和剩余预算并显示间隔。filter handle 不作为恢复状态保存。链数据页可从某条哈希跳转交易查询后返回停止；任务中心支持 typed snapshot、停止/继续和历史交易结果。切链/改 RPC/编辑哈希清空相关旧结果，订阅与迟到回复按视图生命周期隔离，sequence 拒绝旧状态。
- IPC/schema 13：新增 evm-transaction-inspection、evm-pending-transactions、local-base64-decode；12→13 迁移测试覆盖记录、Trace、Artifact、request claim 与 7702 双 nonce ownership 保留。
- 定向验收：新能力 Rust 定向 23 项、Base64 4 项、UI 24 项通过；生产浏览器合成 IPC 已验证监听→明细→返回→停止、任务中心恢复、Base64 解码/复制/错误与主题两个同步调用，1440/900px 无横向溢出、0 console/page error。全量回归与桌面构建结论见下文。未连接真实链、未使用真实秘密或广播交易。

- 集成阶段：Rust 全量 255 passed / 0 failed / 8 ignored；随后追加逐轮网络核验及中途切网测试，pending 定向 13 passed / 0 failed / 1 ignored（崩溃 fixture 由父测试执行）。engine/Tauri fmt、engine clippy(workspace/all-targets/all-features -D warnings)、前端 lint 与 diff --check 通过。Vite build 通过，主 JS 1121.89 kB，保留原有 chunk-size/Browserslist 提示；最终 custom-protocol 桌面调试构建通过，内嵌当前前端资源。前端全量在两 worker 的两次运行中停留于启动无测试结果，确认 worker 等待文件 I/O 后停止；构建结束改用一 worker，保留全部 47 个测试文件与原断言复验。

- 最终前端完整 47 文件 / 167 passed（单 worker、119.37 秒）；无删减测试。当前所有必需检查均通过，两个执行者已冻结，停止在可运行版本供用户检查。`src-tauri/target/debug/blockchainkit` 为本机最新桌面调试版；未宣称 Windows/macOS packaged 验证，也未做真实 RPC 兼容性或鼠标/触控板人工验收。临时 9762 preview 与 9232 测试浏览器已关闭。
- 证据日志：`/tmp/blockchainkit-chain-all-rust.log`、`/tmp/blockchainkit-chain-pending-final.log`、`/tmp/blockchainkit-chain-clippy.log`、`/tmp/blockchainkit-chain-all-ui-serial.log`、`/tmp/blockchainkit-chain-lint-final.log`、`/tmp/blockchainkit-chain-vite.log`、`/tmp/blockchainkit-chain-desktop.log`、`/tmp/blockchainkit-chain-browser-result.log`。WebKit 最终滚动对照 `/tmp/blockchainkit-scroll-final-built.log`；前两次完整前端运行原始日志保留为 `blockchainkit-chain-all-ui.log` 与 `blockchainkit-chain-all-ui-retry.log`。


### 前端性能与工具生命周期底座（2026-11-28）

- 目标保留 OKLCH 亮暗主题、AntD 控件、6px 控件圆角与清晰聚焦反馈；收敛为 44px Topbar、16px 卡片内边距和双栏间距，去掉滚动卡片阴影、背景模糊、页面位移动画及控件冗余动效。浮层使用边框；滚动条仅覆盖滚动面，颜色为静态主题变量。
- `ToolLayout` 统一 `form/result/toolbar`，按主工作区宽度 56rem 切换双栏独立滚动，窄屏保留单列自然滚动。不使用 sticky 或强制合成层，不引入会裁切控件的 paint containment；DataList 保留有实际局部宽度语义的容器查询。Tauri 默认 1200×760，最小 900×540。
- 工具路由及抽屉按需加载；已访问工具/子标签页保留挂载，仅持久化合法工具 ID 偏好。ToolActivityProvider/useToolActive 组合父页与子页可见性；非活跃页停止观察订阅和等待，拒绝旧回复，清空私钥/凭据/待校验 RPC URL 草稿，未执行确认失效。重新显示按原 Operation ID 读取状态，不自动重执行，不因页面隐藏取消已授权 Native 操作。
- 技术详情在展开且页面活跃时才挂载子树，原始 JSON 使用函数 children 延迟序列化；大表保留现有分页。凭据去掉 5 秒轮询，采用初次显示/窗口聚焦/绑定或忘记后事件失效通知，通知只含连接标识，无秘密和权威状态。
- 验收先红后绿覆盖页面草稿保留、懒详情、凭据跨实例同步、隐藏秘密清理、迟到响应、交易恢复与广播确认失效。浏览器独立滚动检查抓到 ABI 顶部工具栏导致高度不定，已通过统一 toolbar 插槽修复；审查修复设置抽屉关闭焦点恢复，保持 Drawer 正常关闭生命周期及内容销毁。
- 测量口径：rAF 帧间隔受显示刷新周期约束，约 17ms 不等于 JavaScript 或绘制占用 17ms；不以“降到 8ms”作为本机 60Hz 的验收目标。加载资源大小、真实滚动溢出、丢帧和后台 IPC 分别验证，不承诺全场景零 CPU 或瞬时加载。

- 后续独立阶段（用户确认）：维持 React + Tauri 技术路线，优先评估底层正式版本升级及 React 新特性。先核对 React/AntD/Tauri/WebKit 兼容性，再以本轮同一组生产页面和合成数据作版本前后对照；分别记录冷启动、切页、滚动、长结果、内存和隐藏页 IPC。版本升级与新特性启用分开测量，收益不足不扩大改造。本轮不混入依赖升级，Slint 全面迁移不作为当前方向。

- 最终验收：前端 50 文件 / 201 测试全部通过；全站 ESLint 0 error / 0 warning、diff --check、Vite 生产构建与 Tauri custom-protocol 桌面调试构建通过。保留 Browserslist 数据陈旧与 Vite 插件耗时提示，无 chunk-size 超限提示。桌面程序于 2026-11-28 22:58:51（Asia/Shanghai）重建，内嵌本轮资源。
- 生产首页实际加载 JS 从 1,121,895 bytes 降到 495,441 bytes（约 56%），工具/设置/任务中心文件首屏未请求；并非整个应用总包缩小到此值。首屏入口 gzip 167.62 kB，CSS 29.46 kB；未强制手动拆 vendor。
- 合成 IPC 浏览器：1200×760 双栏、1000×600/900×600/650×600 单列，无全页横向溢出；左右独立滚动、ToolTabs 高度、Base64 结果保留/详情点击展开、隐藏 pending 5.5 秒无查询、返回按原记录刷新不重启/取消、签名和凭据草稿清理、抽屉恢复焦点均通过，0 console/page error，亮暗截图已检查。
- 本机 GTK/WebKit 最终生产资源：总览程序化滚动 299 帧间隔，P95 17ms、最大 19ms、无 >33.4ms、React commits 0；另以实际 CSS 视口 1200×760 测 ABI 右栏长文本，滚动范围 3088px、左栏 scrollTop 保持 0，P95 17ms、最大 22ms、无 >33.4ms、React commits 0。本机缩放下 Gtk 请求尺寸与 CSS 视口不同，宽屏测试以实际视口为准；不把没有滚动的采样算作通过。仍未替代用户真实鼠标/触控板与各平台 packaged runtime 验收。
- 版本对照基线：React/React DOM 18.3.1、AntD 6.4.3、Tauri API 2.11.1、CLI 2.9.4、Rust tauri 2.11.5、wry 0.55.1、Vite 8.0.14（本机安装/锁定版本，不代表最新正式版）。
- 日志：`/tmp/blockchainkit-architecture-all-ui.log`、`/tmp/blockchainkit-architecture-lint-final.log`、`/tmp/blockchainkit-architecture-vite-final.log`、`/tmp/blockchainkit-architecture-browser.log`、`/tmp/blockchainkit-architecture-scroll.log`、`/tmp/blockchainkit-architecture-scroll-wide.log`、`/tmp/blockchainkit-architecture-desktop.log`。临时浏览器脚本与性能脚本保留于 /tmp，不进入生产包。


### Tauri 与 React 分阶段版本对照（2026-11-28）

- 用户确认先 Tauri、后 React，继续保持 React + Tauri；最多两名执行者。系统、驱动、SSH 和远程部署不在本轮范围；额外风险操作由用户执行。基线 manifest/lock、dist 和可运行桌面程序保存在 `/tmp/blockchainkit-version-comparison/baseline`，保留此前全部工作区改动，无 Git 写操作。
- Tauri 官方发布聚合曾停留于 2.12；GitHub 正式 release 确认 2.13.0 于 2026-11-28 13:31:09 UTC 发布（非 prerelease）。采用 Rust/API/CLI 2.13.0，tauri-build/macros/codegen 2.8.0、runtime/runtime-wry 2.13.0、wry 0.58.2、tao 0.38.0；明确最低 Rust 1.92，本机 1.96 满足。
- 锁审计：npm 仅 Tauri/API/CLI 平台包与根元信息变化；Cargo 移除 115、新增 100 个版本条目，均在 Tauri/build 闭包内。Engine 原有直接依赖及 408 个可达包版本保留；新增 const-oid 来自 codegen→sha2→digest 的共享 feature。系统 GTK3/WebKitGTK 4.1 未升级；WebKitGTK 实际仍为 2.52.6。Rust 绑定包升级不代表替换系统渲染引擎。GLib/GIO 2.70、GTK3 3.24、WebKitGTK 2.40 最低要求未新增提高，既有 Ubuntu 22.04 CI 无需仅因此变更。
- Tauri-only 验收：Vite 生产构建、ESLint、Tauri custom-protocol debug build、Tauri clippy all-targets/all-features -D warnings、fmt 通过；前端 Native 边界 17 文件 / 50 测试通过。隔离 XDG 数据目录的真实桌面握手 protocol 13、本地 Base64、空记录查询及原生应用/窗口主题 IPC 通过；未使用真实链或秘密。
- 同一合成 IPC 浏览器验证宽窄布局、双栏独立滚动、隐藏 pending 无 IPC、返回原任务、不取消/重执行、签名与凭据草稿清空、抽屉关闭恢复焦点，0 console/page error。滚动断言允许不足 1 CSS px 的设备像素取整，仍要求右栏实际位移、左栏严格为 0。
- Tauri-only 首屏 JS 495,441→496,067 bytes；系统 WebKit 宽栏滚动基线/升级均 P95 17ms，均无 >33.4ms、0 React commit。当前桌面显示区域限制使两轮相同 CSS viewport 为 1200×659，不能混同此前 1200×760 的结果；滚动距离均 3189px。尚无框架升级导致滚动提速的证据。重复加载/切页/GC 后 JS 堆对照是生产 Chromium + 合成 IPC，本地 HTTP 禁缓存，浏览器进程和 OS 缓存保持暖态，不是操作系统冷启动或整个应用 RSS。
- React 最新版核验：沙箱 registry 查询 EPERM，网页工具未提供可核验内容；用户亲自从官方 registry 查询 react/react-dom dist-tags，两者 latest 均 19.3.1。以用户提供的结果确定精确升级目标，待安装与整体验收。AntD6.4.3、RTL16.3.2、lucide0.468 的本地 peer 范围兼容19；不自动引入 Activity/Compiler。
- Activity 暂不采用：隐藏时停止 Effect 但保留 state，与当前 inactive Effect 主体清秘密、失效确认、标记返回刷新存在语义冲突。保留 ToolActivityProvider/useToolActive；新特性应在纯版本对照之后，以独立可观察回归测试证明收益。
- 证据目录 `/tmp/blockchainkit-version-comparison`：`tauri-vite.log`、`tauri-native-build.log`、`tauri-clippy.log`、`tauri-native-ui-tests.log`、`tauri-native.json`、`tauri-interactions.log`、`*-scroll-wide.log`、`*-measure.json`。测量脚本不进入生产源码。

- React 依赖安装完成：React/React DOM 精确 19.3.1、scheduler 0.28.0。npm 曾顺带更新 AntD 间接依赖，已按 Tauri 完成时的锁文件收敛；最终只保留上述三个包及 loose-envify 从生产依赖退出后的 dev 元信息变化。所有已安装非可选包与 lock 一致，React peer 无冲突，`npm ls` 无 problems。版本-only 测试、生产资源对照与新 API 回归分别验收。
- 用户授权存储调整：`/tmp` 清理 70 个已识别的旧 Go 测试/发布可执行文件，按 inode 去重约释放 2.0 GiB；保留源码、日志、profile、补丁及本轮版本快照。清理明细 `/tmp/blockchainkit-old-build-cleaned.json`。Cargo/Rustup 原本已指向 `/data/devtools/dev/cargo` 和 `/data/devtools/dev/rustup`，无需迁移下载缓存或工具链。
- 全局 `/data/devtools/dev/cargo/config.toml` 新增 `build.build-dir = "/data/devtools/.rust-storage/build-cache/{workspace-path-hash}"`，与 `.go-storage` 并列；构建子进程的默认 TMPDIR 指向 `.rust-storage/build-tmp`，调用方显式 TMPDIR 优先。使用本机 Cargo 1.96 自带官方文档核对模板支持，并以无依赖临时程序实际 build/run 验证，最终输出仍是项目原有 target 路径。配置本身不会搬移旧缓存；普通项目后续构建填充新位置，本仓库采用下述 Tauri 兼容例外。
- Tauri 兼容例外：审查 tauri-build 2.8.0 发现其仍从 OUT_DIR 推算 bundle resource/sidecar/platform helper 目的目录。新增项目 `.cargo/config.toml` 使用 `{workspace-root}/target` 保持中间与最终产物同目录；本项目已在大盘上，继续复用现有缓存。全局分离配置对其他项目生效，本项目 metadata 再次核验 build_directory=target_directory。若使用显式 `--target-dir`/CARGO_TARGET_DIR，需要同步覆盖 build-dir，使两者一致；不把该例外宣称为 Tauri 已完整支持分离缓存。
- React 版本-only 单 worker 验收：原有 50 文件 / 201 测试通过，新增 useOperationRefresh 的两项 Suspense 回归按预期失败（成功/错误分支均收到未提交的 draft 回调）。原命令 --dir src 下 exclude 路径未排除该文件，故完整日志为 50 passed + 1 failed、201 passed + 2 expected failures；这不是宣称全套已绿。证据 `react-version-tests-src.log`，保留为新 API 修复前红灯；首次不限定 src 的运行未出结果后已停止。
- React 纯版本资源对照：首屏 JS 575,244 bytes（Tauri-only 496,067），entry gzip 190.42 kB，重新出现 500 kB chunk 提示，未通过提高阈值掩盖。7 次暖进程、禁 HTTP 缓存中位 ready 169.2ms，首次 ABI/Base64/链数据 326.7/306.6/307.4ms，复访 10.3/8.0ms，GC 后 JS heap 5,116,960 bytes。合成 IPC 交互全部通过；WebKit 相同 1200×659 宽栏实际滚动 P95 17ms、最大 19ms、0 超过 33.4ms、0 React commit。不能宣称单纯升级提速。
- 纯版本采样定位到新回退：每次首次路由都挂载新的 Suspense fallback，React19 retry 提交存在 300ms 节流。本地生产源码及独立资源时序共同支持：工具 JS 已在点击后 9.8–27.3ms 内完成，而 UI 稳定等到约 300ms。需要单独调整导航边界后复测，不放行该体验回退。证据 `react-measure.json`、`react-lazy-diagnostic-measure.json`、`react-interactions.log`、`react-scroll-wide.log`。
- 新 API 独立验证：useOperationRefresh 使用 useEffectEvent，只读取最新已提交回调；保留 active/id 依赖、隐藏标记、AbortController 和迟到结果防护。Suspense 未提交回调回归由红转绿，完整 51 文件 / 203 测试通过（`react-effect-event-tests.log`）。此改动提升并发语义正确性，不作为滚动提速证据。
- React19 导航兼容实现：main 使用稳定共享 Suspense，导航采用 transition；新模块加载期间旧页面保持已提交可见状态，实际切换后沿用 active=false 清秘密/停观察。ToolPage 与抽屉仅在成功提交后的 effect 标记 visited，放弃的 A 不会作为悬挂隐藏页阻塞 B。恢复上次工具时先提交普通 loading primary，再 transition 加载，无 dashboard 闪现；抽屉保持独立稳定边界，打开 transition、关闭即时。已访问工具不再自行抛出数据 Suspense，未来此类数据等待须由工具局部边界承接，约定已补入 code-constraints。
- 壳层定向 2 文件 / 8 项通过，覆盖真实 deferred React.lazy、旧页等待期间仍活跃、新页提交后秘密清空/订阅停止、草稿保留不重挂、快速 A→B、放弃的冷启动目标、两个抽屉首次打开取消后不重开及后续任务选择。另一执行者完成只读交叉复核；实际消除 300ms 等待须由生产采样确认，不能由 act 环境单测推定。
- 最终集成发现并继续处理两项 DOM commit→passive effect 间歇竞态：ArtifactViewer 首次初始化可能使已点击的证据请求失效；Pending 测试在新记录 DOM 可见后立刻访问尚未注册的 watcher。原样定向复测两文件 19/19 通过，不能据此忽略完整运行中的失败；需确定性 commit 边界回归证明并修复。另调整 App 的集成断言为等待目标页标题随 transition 提交，未删减功能断言。
- 提交时序回归已确定性复现两处缺陷（`commit-race-red.log`，2 项失败）：证据按钮在 DOM 提交后、passive 初始化前点击会被重置；继续监听创建新记录后、旧订阅清理前的错误会污染新记录。ArtifactViewer 的小型失效/重置移到 layout effect，IPC 仍只由显式点击发起；Pending 在 snapshot/error 回调入口核对最新记录 ID，订阅注册仍保留 passive effect。修复后 5 文件 / 34 项通过（`commit-race-green.log`）；Pending 两项原测试等待公开订阅 API 注册后再注入回调，末次 11/11 通过。没有用延时、移除断言或迁移 IPC 到绘制前来规避问题。
- React 适配后完整验证（2026-11-29）：52 文件 / 211 测试全部通过（单 worker，114.62 秒，`final-ui-verified.log`）；ESLint 通过（`final-lint-verified.log`），Vite 生产构建通过（`final-vite.log`）。保留 Browserslist 数据陈旧及入口超过 500 kB 提示。生产资源、manifest/lock 已保存为 `react-compatible` 快照，性能采样在测试/构建结束后独立执行。
- 最终生产对照采用同机同存储的 7 次采样中位数，旧版复采用于检查时段漂移：ready 124.1→161.8ms，首屏 JS 495,441→575,739 bytes，GC 后 JS heap 4,878,596→5,365,980 bytes。首次 ABI/Base64/链数据为 92.5/19.2/41.1→96.9/24.5/47.9ms；复访 ABI/Base64 为 7.4/8.5→13.7/8.5ms。React19 纯版本的约 300ms 首次导航回退已消除，但首屏就绪约 +30%、JS 约 +16%、堆约 +10%，不能宣称升级本身提速。ready 不是 FCP，JS 堆不是进程 RSS；不是 OS 冷启动测量。证据 `baseline-repeat-measure.json`、`react-compatible-measure.json`。
- 恢复上次 ABI / 首次设置抽屉 / 首次任务抽屉：纯版本补采 476.5/381.1/371.3ms，兼容版 245.5/109.5/108.1ms；无 dashboard 闪现，0 console error。原纯版本采样 457/376.9/371.4ms 也保留；曾有只读文件检索可能与诊断阶段相邻，补采独立完成，没有删除较慢结果。证据 `react-compatible-restore-drawers.json` 及对应纯版本文件。
- 最终合成 IPC 交互验收通过：宽窄布局、独立滚动、隐藏页停止观察、返回原任务、草稿保留、秘密清空与抽屉焦点恢复，0 console/page error；亮暗截图已检查。WebKit 宽栏实际滚动 299 帧，P95 17ms、最大 22ms、无 >33.4ms、0 React commit、左栏不动；本次实际 CSS viewport 1200×760，与纯版本阶段 1200×659 不同，只判定各自滚动验收通过，不作严格等尺寸性能归因。证据 `react-compatible-interactions.log`、`react-compatible-scroll-wide.log`、`react-compatible-light.png` / `react-compatible-dark.png`。
- 最终 Tauri custom-protocol 桌面调试构建通过（离线、锁定依赖，`final-native-build.log`），2026-11-29 00:32:09（Asia/Shanghai）生成 `src-tauri/target/debug/blockchainkit`，内嵌本轮 React19 适配资源。隔离 XDG 目录的真实桌面验收通过：protocol 13、Native 本地 Base64、真实懒加载 Base64 页面输入→点击解码→显示 Hello、执行前后 Operation 数均为 0、原生应用/窗口主题同步。证据 `final-native-runtime.log`、`react-compatible-native.json`。未使用真实 RPC/秘密或广播交易，未替代 Windows/macOS packaged runtime 及用户真实鼠标/触控板验收。
- 阶段结论：保留 Tauri 2.13.0 + React/React DOM 19.3.1，以及有回归证明的 useEffectEvent 和导航兼容改动；不启用 Activity/Compiler，不把升级包装为性能提升。后续工具继续复用 ToolLayout 与 active 生命周期协议。临时 9762/9763 服务器、指定隔离 profile 的 9232 Chrome 和最终原生验收进程/9234 inspector 均已关闭；四阶段资源与日志保留，用户 9754 服务未操作。

### 滚动与样式收尾（2026-11-29）

- 用户确认隐藏左侧导航与工具页的滚动条滑块，保留原生滚轮、触控板及键盘滚动。使用定向 scrollbar-width/::-webkit-scrollbar 样式，不以 overflow:hidden 隐藏滑块、不恢复通配符样式；页面、双栏与侧栏提供可聚焦滚动面，新局部滚动容器可使用 scroll-surface。
- 宽屏仅由页面直接子级 ToolLayout/ToolTabs 接管视口高度，不再搜索隐藏 Tab 或任意深层布局。ToolTabs 的每个 pane 保留自身滚动，允许普通长内容与双栏表单共存；单页以 ToolLayout 或 ToolTabs 为根，避免额外 wrapper 破坏高度约束。
- AntD 控件聚焦 outline 统一为主题 ring，静态 holderRender 同样禁用 wave；工具 Tab 的内容包装与实际调用者 items 按依赖缓存，语言和 active 变化仍正常传播。
- 暂不添加 LRU：当前保活集合受注册工具数量约束，卸载淘汰会丢失非秘密草稿与结果；以后依据内存测量和明确的草稿保留策略再决定。暂不为消除 chunk 警告单独拆 AntD；保留已测量的分包方式与警告。
- 后续设计待核对（用户要求后置）：优先考虑关联本地 Foundry/Hardhat 项目目录并发现构建产物中的 ABI，减少手工复制；先核对当前能力、产物格式与目录访问边界，再决定书签、跨工具联动和新面板范围。本轮仅完成样式收尾及 Git 保存，不实现这些扩展。
- 验收：相关现有 6 个测试文件 / 15 项通过，ESLint、diff --check、Vite 生产构建及 Tauri custom-protocol 离线构建通过。Chromium 与本机 WebKit 五个场景均通过真实滚轮/PageDown输入：宽屏左右独立滚动、窄屏自然页滚动、侧栏滚动、保留隐藏双栏的混合 Tab、普通长页面内隐藏嵌套布局；滚动条计算样式为 none/0px，亮暗焦点清晰、Tab 中英文更新正常，Chromium 0 console error。WebKit 首次测试因系统缩放未达宽屏断点，保留该原始记录，按实际 CSS 视口校正后通过；不作为产品缺陷或性能测量。浏览器证据 `/tmp/blockchainkit-scrollbar-validation`，构建和单测日志 `/tmp/blockchainkit-scroll-affordance-*.log`。

### 项目 ABI 与 Contract Target（2026-11-29）

- 用户确认 Foundry、Hardhat 都是日常工作流，授权首个纵向交付：关联项目 → 发现现有 ABI → 显式采用 → 保存 Contract Target → 沿用合约读写面板。本轮不扩侧栏，不纳入 RPC Console、7702、模拟或新的链上功能。
- Native Core 新增独立 ABI 文件端口与有界本地文件适配器，识别默认 `out` / `artifacts` 中的 ABI JSON 数组或含 `abi` 的编译产物；允许指定项目内相对产物目录（含 `.`）及导入单文件。界面目前输入绝对路径，不增加原生目录选择器依赖。不执行项目配置、编译脚本，不访问真实节点。编译产物保持用户文件身份，不混入 Managed Artifact。
- 同名合约按相对产物路径区分；列表只持有摘要，采用时才读取并验证 ABI。目录刷新原子替换成功索引，文件变化后需刷新并重新选择；刷新失败保留旧索引，刷新成功也不自动改动当前 ABI。显式采用会清除旧参数、结果和未执行确认，旧请求不能回写新的调试上下文。
- Contract Target 持久化名称、地址、规范化链标识、RPC 连接指纹及固定 ABI 快照，来源仅为溯源信息。相同 chain ID 的不同 RPC 分离，不存 endpoint 字符串和连接凭据，复用凭据碰撞检查。预设与粘贴 ABI 同样可保存；重启和原项目文件移走不影响读取快照；移除关联只删索引，保留用户文件和已保存目标。
- 沿用 ToolLayout、active 生命周期与原有 Operation/写入确认路径；隐藏时不发起扫描或后台轮询。SQLite schema 13→14 增加两个库表及连接索引，保留原 Operation 数据；协议仍为 13，以增量 capability `local-contract-library` 暴露 10 个命令，JS 仅负责 IPC 映射。
- 资源边界：32 个项目、256 个目标；每项目最多 2048 个 ABI / 2 MiB 索引，单 ABI 256 KiB、编译 JSON 8 MiB，扫描累计读取 256 MiB / 8192 项 / 8 层目录。文件操作在阻塞工作线程执行，5 秒协作式截止、最多 2 个工作槽，超时后槽位保留至实际工作结束，迟到工作不能保存索引。跳过符号链接和 build-info/cache/node_modules/.git，复核路径范围、文件摘要及项目根替换。
- Rust 回归共 266 项通过：28 unit、10 contract_library、18 store_migration、其余 31 个集成测试程序合计 210 项；8 个预期忽略项为 7 个由父测试启动的崩溃子进程入口及 1 个外部 live RPC 测试。首轮集成测试因全局 TMPDIR 指向沙箱只读目录失败，显式 `TMPDIR=/tmp` 后重跑失败/未运行项通过，无生产代码修改。Engine fmt/Clippy 与 Tauri 全目标/全特性 Clippy 通过。
- 前端完整运行中 52 文件 / 215 项通过，ContractInteractPanel.library 与 PublicRpcEditor 两个文件因 worker 启动超时未运行，原日志保留；仅补跑这两个文件后 2 文件 / 12 项通过，合计覆盖 54 文件 / 227 项，包含新 ABI 采用与旧写入准备回包的竞态。Vitest agent reporter 不即时打印成功文件，FUSE 项目盘上的 import/environment 初始化较慢，不将这段耗时当作应用运行性能。随后仅修正新增测试 helper 的异步 act 等待，该文件 10/10 再次通过、无 stderr/act 警告，单文件 ESLint 通过；未抑制 console、削弱断言或改动生产代码。证据 `contract-library-act-tests.log`（完整路径 `/tmp/blockchainkit-contract-library-act-tests.log`）。
- 最终生产 Chromium 验收通过：真实 AntD 搜索筛选 Hardhat 产物、采用、保存、读取快照和合成 IPC 调用 42；常用目标选择器前置后位于 y=276，早于 ABI 来源且首屏可见。1440/650 宽度、亮暗主题共 6 张截图无横向溢出与 console/page error，使用既有独立滚动布局。ESLint 与最终 Vite 构建通过；保留既有 Browserslist 数据陈旧与入口超过 500 kB 提示，没有新增依赖。
- 最终 Tauri custom-protocol 离线构建通过，产物 `src-tauri/target/debug/blockchainkit`。隔离 XDG 数据的实际 Linux/WebKit 桌面完成：同时发现合成 Foundry/Hardhat 产物 → 采用 → 保存目标 → 通过原 Operation 调用返回 42；删除仅本轮生成的测试项目后，退出并重启应用 → 选择常用目标 → 仍返回 42。验证 endpoint 隔离与摘要不含完整 ABI；两次均为 succeeded/read，仅 4 个 localhost RPC（2 个 eth_chainId、2 个 eth_call），无真实节点访问或广播。验收脚本早期 DOM 对象序列化和控件未启用时点击导致的失败记录保留，修正脚本后通过，未修改产品以迎合脚本。
- 证据目录 `/tmp/blockchainkit-contract-library-validation`：最终 `chromium-results.json` 与六张截图；实际桌面 `native-validation-20261129-020011` 的两个结果、RPC 请求及隔离数据。检查日志为 `/tmp/blockchainkit-contract-library-{frontend,frontend-retry,engine-tests,engine-integration-tests,tauri-clippy-final,vite-final,native-build-final,native-runtime-verified}.log`。本轮运行验证限本机 Linux/WebKit 与本地夹具，不替代真实链和 Windows/macOS 打包运行验收。专用截图 9766/9237、桌面 inspector 9236 与模拟 RPC 9866 已停止，用户 9754 服务未操作。

### 用户修订：单目录与链上调试（2026-11-29，实施中）

- 本节取代上一节的后续产品方向，保留上一节作为实际实现与验收历史。用户明确不需要项目管理、常用目标或保存目标；目标是链、合约地址、本地 ABI 目录与交易哈希之间的直接调试流程。用户已授权两位执行者按以下切片实施，验收结果逐片补充。
- 页面仍在现有合约入口，采用「合约调用 / 交易调试」两个模式，共享链/RPC、合约地址及单一目录。ABI 目录常态仅一行：路径、扫描数量、刷新；选择/编辑路径按需展开。目录直接提供已有编译 JSON，不要求登记项目、配置构建工具或维护地址簿。Foundry/Hardhat 产物解析及单文件/粘贴的次要入口可复用。
- 函数下拉保留读写区分，新增固定宽度的 4-byte selector，与完整规范签名同时显示，例如 `读 balanceOf(address) 0x70a08231`；支持按名称、完整签名或 selector 搜索，选中后可复制 selector。selector 由 Native 从已解析 ABI 生成，React 不自行计算。重载函数各自显示签名和 selector，不因函数名相同合并。
- 调用模式展示函数、参数和调用/准备计划动作；交易调试模式新增 txhash 与「分析交易」。结果按 Input、Error、Events、原始证据展示，保留来源与当前解析使用的文件路径。首版要求明确填写关注地址并选择目录 ABI，不根据 tx.to 自动填地址或匹配文件；不能把关注地址 ABI 套给其他目标的顶层 input。
- 严格定位与失败语义：目录/文件不可读、文件摘要过期、候选无法唯一定位、selector 或参数布局不匹配均明确报错。歧义列出路径供显式选定，不取第一个候选；不能解码时保留 raw，不输出猜测参数。某条日志错误不抹掉其他已明确解析的条目。调用在 ABI 无效/未明确选定时不可准备写入。selector 相同只说明接口候选，不能据此断言本地编译版本与部署地址一致。
- 交易取证复用既有 TransactionInspection 的链身份、hash/区块一致性和持久化证据，保持 ReceiptFacts 格式不变；调试结果另含有界、逐条校验的日志投影。独立严格解码器复用已安装的 Alloy 解析能力，支持 calldata、事件及 Error(string)、Panic(uint256)、custom error。每条日志保留原始内容和 emitter，并检查回执元数据；其他 emitter 不自动套用当前 ABI。多个相同 selector/topic 候选明确报歧义，解码后重编码一致性校验拒绝不匹配布局；indexed 动态值明确标记为无法还原的哈希。
- 错误来源明确分层：失败 receipt 只证明执行失败。已有 revert bytes 才解码；缺失时展示「交易失败，未取得回滚数据」，提供显式的进一步追踪入口。显式点击才对已入块的失败交易调用固定参数的 debug_traceTransaction/callTracer（onlyTopCall），最多等待 5 秒，并沿用 RPC 响应大小上限。校验顶层 from/to/input 与原交易一致；节点不支持、超时或返回畸形数据时保留 Input/Events 并明确展示追踪失败。本轮不实现 eth_call 重放，也不将模拟结果冒充原交易错误。ABI 文件定位先到产物及其来源路径，源码行级定位/单步调试另需匹配编译信息与执行轨迹，不在首个切片中承诺。
- 本地目录建立临时的有界文件索引；刷新开始即使旧快照和当前采用的 ABI 失效，必须重新明确选择文件，不静默替换成更新版本。移除运行中的项目/目标 CRUD 和数据库写入职责，保留既有项目/目标表及行。由于新增持久化 plan/result 变体，schema 从 14 前向推进到 15，使旧二进制拒绝误读；不降级、不删除用户库数据，操作证据继续走原 Operation/Managed Artifact。要复现历史解析时保存本次采用的 ABI 证据及摘要，不建立常用目标库。
- 落地顺序：① 单目录界面与 Native 扫描收敛 + 函数 selector；② txhash → Input/Events 严格解码及来源/错误展示；③ 原交易 revert 数据获取与 Error 解码。每片独立验证，复用 ToolLayout、active 生命周期、隐藏清秘密和拒绝迟到回包。验收覆盖重复文件/selector 冲突、过期文件、错误参数布局、多个日志 emitter、未知/畸形日志、失败无 revert bytes、节点不支持 trace，以及历史结果不随目录刷新漂移。

- 切片①已实现：运行接口收敛为 scan_abi_directory/read_directory_abi/read_abi_file，能力名 local-abi-directory；扫描直接递归所选目录。Native 分配临时 scan_id，并防止迟到扫描覆盖当前目录；目录/文件读取先使旧 ABI 和未执行确认失效。函数 selector 由 Alloy 生成。目录适配器继续限制 2048 项/2 MiB 索引、256 KiB ABI、8 MiB JSON、256 MiB/8192 项/8 层扫描，以及 5 秒协作预算/2 个工作槽。

- 切片②③已实现，最终整合验收进行中：start_transaction_debug 返回原有 OperationDto，能力名 evm-transaction-debug，保存实际采用的 ABI 与目录选取证据。相同 request_id 在文件变化、目录刷新和重启后返回原记录，不重复 RPC；不同语义输入冲突。结果复用于合约页面与任务中心。每项解码最多 64 KiB 原始数据、4096 展开节点/累计 64 KiB 动态值，最多 1024 日志、1 MiB 总解析结果；匿名事件和其他 emitter 不猜测。
- 前端保留历史分析并根据当前网络/地址/哈希/ABI 标记是否过期；隐藏、切模式或改输入时拒绝迟到响应，切离调用模式立即清私钥草稿和未执行确认。Input/Error/Events 分区展示、事件每页 10 条，原始大证据按需展开。额外回归发现并修复重复输入相同哈希使 AbortController 无法重建的问题；明确失效增加视图版本，即使输入值不变也可再次分析，旧回包不能覆盖新结果。
- 验证进度：Engine 全量 283 项通过、8 项预期跳过（崩溃子进程入口及显式 live RPC），日志 `/tmp/blockchainkit-engine-final-tests.log`；Engine all-targets Clippy -D warnings 通过（`/tmp/blockchainkit-engine-final-clippy.log`）；最终严格 padding/大小写边界补测待收尾。全仓 ESLint 通过（`/tmp/blockchainkit-abi-debug-final-lint.log`）。前端较早合并定向 46/46 通过，最终补测曾出现 worker 启动超时、零断言执行；保留原始日志，最终全量重跑 56 文件 / 249 项全部通过（`/tmp/blockchainkit-abi-debug-final-ui.log`），包含同值哈希修复后的 18 项目录/交互测试和 9 项调试结果展示测试。保留既有 OperationCenter act 警告和 App 测试 NaN height 提示，不屏蔽控制台。

- 用户要求于本轮停止：已终止仍在运行的 Vite 构建并停止执行者。保留全部源代码与测试证据，不进行 Git 提交。本轮最终 Vite/Tauri 构建及桌面/截图验收尚未完成，不能标记为完整交付；Engine 最终定向回归日志已结束且 transaction_inspection 4/4 通过，后续恢复时先核对整份日志。未启动本轮桌面模拟节点/截图服务，用户 9754 未操作。

### 夜间能力接入与统筹验收（2026-11-29）

- 本轮按用户授权由两名执行者实施、主执行者负责接口编排与交叉验收，按子任务保存 Git 版本；不推送远端。先保存此前单目录 ABI / 交易调试工作区为 `d3ae433`，随后在原框架上增量接入。用户明确保留「单目录 ABI + 链/合约地址 + 方法/selector」方向，不恢复项目管理、常用目标或书签设计。
- 复用 ToolLayout、ToolTabs、ToolActivityProvider、SessionIdentityControl 与 WriteOperationPanel；RPC、文件、ABI/哈希计算及执行权威仍在 Native Core。协议保持 13，以 capability 增量识别能力；SQLite schema 前向至 17，保留旧记录与原计划 digest 的可读性。未新增第三方依赖。

| 能力 | 接入位置与完成范围 | 子任务版本 |
| --- | --- | --- |
| 7702 查询/撤销 | 链数据「账户委托 / 7702」；空代码、委托、其他合约分类，匹配签名账户，准备后确认，回执区块复核 | `bddb46b` |
| 链数据排障 | calldata/selector、送入 ABI 解码、精确可读金额/手续费；Code/Storage 与 EIP-1967 三槽；Receipt Logs 原始信息及单条事件严格解码 | `bddb46b` |
| RPC 控制台 | 独立入口，模板/JSON 参数、响应/耗时/curl；节点管理和未知效果显式确认，幂等/崩溃后不重执行；禁止绕过交易路径的广播方法 | `f442eeb` |
| 合约交互 | 保留单目录布局；自定义 from / 历史 block 的读调用及写函数 eth_call 模拟、revert 展示、Calldata 导出、Ownable/AccessControl/ERC-4626/Proxy 预设 | `e228a27` |
| 本地编码与哈希 | 合并原 ABI、单位、Base64 入口；Keccak/Selector/Topic0、UTF-8/Hex/Bytes32/uint256/Base64、EIP-55、UTC 时间戳，全部本地计算 | `fb40912` |
| 批量 | CSV/TXT 文本导入；新增同合约/同只读函数多行参数，复用持久化 ReadBatch，独立结果/停止/导出；导出文本防表格公式执行 | `fb40912`、`fbb2e8d` |
| Solana 检查 | 同页交易/账户 Tab；Signature 状态、slot、fee、日志；Pubkey owner、lamports、数据长度、可执行性，区分链上失败和查询失败 | `d06c95b` |
| 高级转账与替换 | Nonce/Gas/1559或Legacy费率/Data；已提交或结果不确定的独立交易可准备同Nonce加速/0原生币自转取消，完整二次确认 | `5efb782` |

- 批量合约参数使用每行一个 JSON **字符串数组**，数值也加引号，如 `["9007199254740993"]`、`["0xOwner", "0xSpender"]`，最多 50 行、并发 8。ABI 与编码边界在 Native 校验，只允许 view/pure；各行可能来自不同区块。文件导入使用本地绝对路径，仅把 UTF-8 CSV/TXT 文本填入草稿，不自动查询或广播；不会推断任意 CSV 的列语义。
- 高级参数与确认数据保持十进制字符串，不经过 JS Number。替换默认两项 1559 费率同时提高 20%；Native 至少要求 12.5%，UI 百分比输入为 13–1000 整数。替换保留原交易核对路径，Nonce 所有权仅在新广播意图原子提交时转移；已成交、批次子交易和 7702 撤销不能使用该快捷入口。取消要求发送账户当前代码为空，避免 7702 委托账户自调用触发代码。
- 交叉审阅发现并纳入修复：旧回执记录增加 logs 字段需保留缺省序列化；合约批量 ABI 归一化移至 Adapter；RPC 广播别名封锁；CSV 公式文本保护；转账草稿改动再改回不得恢复旧确认；未知网络原生币不能误标为 ETH。
- 首轮生产浏览器检查已覆盖 8 个视图、1440/650 宽度与亮/暗主题 32 张截图，无页面或面板横向溢出、无 console error；包含 calldata→ABI、RPC 管理请求先确认、单目录合约选函数/参数/导出及展开高级读取设置。最终资源、批量/高级转账补充检查及全量测试结果在本节末记录。
- 可选 EIP-191/EIP-712 签名/验签及额外独立面板本轮未实施；先完成上述核心任务的可运行版本与验收，不把未实现功能列入交付。

- 人工验收入口：① 链数据 → 账户委托 / 7702，观察状态后准备撤销；② 链数据 → 交易，查看 input/费用/日志并送入 ABI 解码；③ Code / Storage 读取三个 EIP-1967 槽；④ RPC 控制台读取并检查节点管理请求的二次确认；⑤ 合约单目录选 ABI/方法/selector，生成 Calldata 或指定 from/历史区块模拟；⑥ 批量工作台 → 合约只读，导入参数文本并核对逐行结果；⑦ 转账展开高级选项，再从已提交记录准备同 Nonce 替换；⑧ 编码与哈希工具、Solana 交易/账户 Tab。涉及真实交易的人工验收仍需操作者自行选择网络与签名身份。
- 公共能力注册、导航/ABI 跳转、任务中心、CSV 导出及生命周期收口版本为 `11dfb5d`；币种展示修复为 `c1a5f04`。`fbb2e8d` 同时包含两项已审阅 RPC 广播别名/参数匹配补丁（并行暂存发生交叉，已核对无改动丢失，保留历史未重写）。

- 完整 Engine 回归：321 passed / 0 failed / 8 ignored，串行、离线、`TMPDIR=/tmp`，包含旧版本迁移、秘密扫描、幂等、崩溃恢复、Solana、批量与替换的真实 HTTP loopback 测试；8 个忽略项为由父测试启动的崩溃子进程 fixture 与显式 live RPC。`cargo clippy --workspace --all-targets --all-features -- -D warnings`、Engine/Tauri fmt 与全仓 ESLint 通过。
- 前端合并验收覆盖 71 文件 / 316 项通过：完整轮次运行了 70 文件 / 311 项，其中 2 个新增币种断言遇到测试启动后修改源码造成的旧 Vite transform（失败 DOM 仍为 ETH）；冻结源码后 Inspection/OperationCenter/ContractDebugResult/ReceiptLogs 4 文件 35 项全过，未改断言。ReadBatchOperationPanel 因 worker 启动超时未运行，随后与新增 WriteOperationPanel 确认回归合跑 2 文件 15 项通过。保留初次失败日志，不把全量第一轮称为全绿。转账 8 个草稿字段的改动/改回、隐藏后改回均不能复活旧确认。
- 最终 Vite 生产构建通过（`blockchainkit-night-vite-accepted.log`）；保留原有 Browserslist 陈旧数据与入口超过 500 kB 提示，不通过抬高阈值隐藏。最初一次构建因验收中新修复需纳入而终止，保留 `blockchainkit-night-vite-final.log`。
- 最终生产 Chromium 合成 IPC 验收：11 个视图 × 1440/650 宽度 × 亮/暗主题，共 44 张截图；无页面/面板横向溢出，0 console error。覆盖单目录合约布局、calldata→ABI、RPC 管理请求先确认、批量只读结果、`9007199254740993` Nonce 精确展示、替换准备不自动广播、切页使子计划确认失效。合成签名身份仅用于 UI fixture，不是真实密钥。
- 本轮证据：`/tmp/blockchainkit-night-engine-accepted.log`、`/tmp/blockchainkit-night-engine-clippy.log`、`/tmp/blockchainkit-night-full-ui-final.{log,json}`、`/tmp/blockchainkit-night-ui-retry.{log,json}`、`/tmp/blockchainkit-inspection-locale-isolation.log`、`/tmp/blockchainkit-night-eslint-accepted.log`、`/tmp/blockchainkit-night-fmt-accepted.log`、`/tmp/blockchainkit-cancel-gas-rpc-final.log`。截图与交互结果位于 `/tmp/blockchainkit-night-validation/chromium-results.json` 和同目录 PNG。

- 最终 Tauri `custom-protocol` 离线桌面调试构建通过，`src-tauri/target/debug/blockchainkit` 内嵌本轮最终前端。隔离 XDG 数据目录的实际 Linux/WebKit + Native IPC 验收通过：protocol 13 / 28 capabilities；本地 hash、字节、负毫秒 UTC、7702 代码分类、超大 storage/block 数值、BOM/CRLF 文件导入、Calldata、模拟参数均正确，且本地计算不创建 Operation。
- 真实 Native loopback 验证 Storage、两行合约读取、节点管理请求未确认拒绝/确认执行/同 request_id 不重复执行、广播别名拒绝、Solana 账户 u64 最大值与交易状态/fee；UI 实际计算 transfer selector 得到 `0xa9059cbb`。共 13 个 localhost RPC，节点管理请求恰好派发一次，无 send 方法，无真实密钥或外部链调用。结果位于 `/tmp/blockchainkit-night-validation/native-results.json`、`native-rpc-calls.json`、`native-run.log`；数据目录与 app 日志一并留存。
- 此验收范围为本机 Linux/WebKit、生产 Chromium 合成 IPC 与本地协议夹具；不宣称真实公共 RPC、Windows/macOS packaged 或人工鼠标/触控板全场景验证。专用 9234/9237 inspector 和 9766 预览进程已关闭，未操作用户 9754 服务。
- Tauri workspace / all-targets / all-features Clippy `-D warnings` 最终通过（`/tmp/blockchainkit-night-tauri-clippy.log`），最终 diff --check 通过。桌面程序于 2026-11-29 04:19（Asia/Shanghai）生成。本轮停止在源代码、测试、生产前端和可运行桌面程序一致的验收版本，所有实现子任务已保存 Git，未推送。


## 2026-11-29 后续：签名、交易 ABI 接力与滚动修复

- 用户继续授权可选 EIP-191 / EIP-712 签名与地址恢复，并反馈 7702、Code / Storage 纵向滚动卡住。本轮仍保留单 ABI 目录，不恢复项目/目标管理；由两个执行者分别处理签名与链检查，统筹者负责公共接线、交叉审阅和整体验收。
- 新增独立“签名与验签”入口。EIP-191 personal-sign 接受 UTF-8 或完整 hex 字节；EIP-712 接受完整 JSON 文本，展示 signing digest、domain separator、struct hash 与完整消息。恢复/比对预期地址无需身份，支持 65 字节 r/s/v 与 ERC-2098 紧凑签名；恢复只代表 EOA 密码学结果，不声称 EIP-1271 或业务授权成立。
- 签名通过既有 Session Identity owner，使用 `prepare_message_signature` → 精确 plan digest 二次确认 → `execute_message_signature`。新增 `sign` Effect Class / `local` Adapter / `signature` Result grammar，以既有 Finite 状态转换、durable claim/record/event 实现，schema 18 阻止旧程序误读；IPC protocol 13 增量能力 `evm-message-signatures`。无通用 sign_hash IPC、无网络发送。签名可作为可执行授权，结果显式提示分享含义；成功记录落盘后才交付结果，重复执行只取原记录。
- 输入/身份编辑、隐藏、模式切换使旧确认失效；离开签名模式清空未导入私钥。任务中心可重建只读签名结果，不恢复确认。Native 限制消息 128 KiB、JSON 深度/节点/数组/类型展开，拒绝重复键、丢失/未声明字段、超范围数值和事务 v；大整数使用带引号的十进制字符串。当前要求标准 EIP712Domain 字段顺序，明确拒绝递归类型。
- 滚动缺陷已建立真实 CDP mouseWheel 红测：窄屏存在超出视区的内容但 scrollTop 始终为 0；移除内层 `.tool-page` 的滚动隔离后恢复。修复只撤掉链检查保留子页上的重复页面容器类，保持宽屏 ToolLayout 两栏独立滚动、窄屏壳层整页滚动。可重复脚本在 `scripts/browser/chain-inspector-scroll.mjs`，覆盖 7702、Code、Storage 两种宽度及左右内容区。
- 交易结果新增“选择 ABI 分析交易”，将哈希、接收地址、原查询 RPC/网络作为一次性草稿带到合约交易调试。接收页清除旧 ABI/结果/写确认，要求重新明确选择目录 ABI 再分析；不自动 trace/发送，不修改全局 RPC 配置，Native 继续核验网络、交易 recipient 与实际文件 digest。
- 实现版本：`2dc6359` 保存滚动修复、真实滚轮复验脚本与交易 ABI 接力；`cac710d` 保存签名/恢复、Native 生命周期、schema 18 与任务中心接线。未新增 SDK 或独立身份库，仅开启既有 Alloy 的 `eip712` feature。
- Engine 最终回归覆盖 334 项通过、8 项预期忽略：完整轮次 333 passed / 1 failed / 8 ignored，唯一失败是未来 schema 拒绝测试仍断言 supported=17；更新为 18 后迁移文件 21/21 通过。签名专项 12/12，涵盖 EIP-712 Mail/2098 标准向量、UTF-8 字节长度、high-s 归一化、精确数值/输入边界、确认/取消竞争、重启恢复与秘密扫描。原失败日志保留于 `/tmp/blockchainkit-followup-engine.log`，迁移复验为 `/tmp/blockchainkit-followup-migration-final.log`。
- 冻结源码后的完整前端测试 74 文件 / 348 项一次通过（745.75 秒，包含文件系统导入等待），报告 `/tmp/blockchainkit-followup-full-ui.{log,json}`。保留既有 React act 与高度测量提示；此前发现的签名隐藏后迟到 prepare 响应已通过取消当前 AbortController 修复，并有回归断言。Engine/Tauri workspace、all-targets、all-features Clippy `-D warnings`、两侧 fmt、全仓 ESLint 及 diff --check 通过。
- 最终 Vite 构建与 Tauri `custom-protocol` 离线桌面调试构建通过，程序位于 `src-tauri/target/debug/blockchainkit`。保留 Browserslist 陈旧数据、入口 chunk 大于 500 kB 和插件耗时提示。日志为 `/tmp/blockchainkit-followup-vite-final.log`、`/tmp/blockchainkit-followup-tauri-build.log`、`/tmp/blockchainkit-followup-{engine,tauri}-clippy.log`、`/tmp/blockchainkit-followup-eslint-final.log`。
- 最终生产产物入口 SHA-256 为 `562c199e9828e31228c75199d3057685c07bd2ff021c0b816268c54ce3f83b7e`。禁用缓存后重新完成 7702/Code/Storage 12/12 真实滚轮检查，底部实际进入视口；交易 → 原 BSC RPC/网络 → 目录 ABI → 显式参数分析全流程通过，仅一次 `start_transaction_debug`，`trace=false`，全局连接设置不变。报告 `/tmp/blockchainkit-night-validation/chain-inspector-final-build-acceptance.json`、`scroll-regression-final.json`、`transaction-abi-handoff-final.json`，原始红测保留。
- 签名页同一最终产物的 72/72 布局/真实滚轮检查通过：1440/650 × 600、亮/暗主题、191 UTF-8/191 Hex/712、恢复/准备/签后、form/result。确认/取消按钮均可达，签后保留完整消息预览，无横向溢出，0 console/runtime errors；108 张最终截图及报告在 `/tmp/blockchainkit-signature-visual/`。此项使用合成 IPC；真实密码学由下一项验证。
- 隔离 XDG 目录的实际 Linux/WebKit + Native IPC 验收通过：protocol 13 / 29 capabilities；随机生成临时身份，对 191 中文消息和 712 Mail 实际签名，检查未确认/错误 digest 拒绝、重复准备与执行幂等、65/64 字节恢复、预期地址不匹配、取消后不能签名以及记录无私钥/身份引用。桌面 UI 实际恢复和二次确认签名均通过，导入后私钥输入已清空。此前脚本仅匹配中文 label，在英文 Native 环境未找到字段；补齐双语选择器后复验通过，未改生产代码，首轮日志保留。
- Native 报告为 `/tmp/blockchainkit-signature-validation/native-results.json`、`native-rpc-calls.json`、`native-run.log`。同时复验既有本地计算、Storage、合约批量读取、RPC 二次确认和 Solana 路径，共 13 个 loopback RPC、节点管理调用恰好一次，没有 send 方法或外部链广播；签名仅在本机进行。此范围不等于公共 RPC 或 Windows/macOS packaged 验证。
- 人工复验：① 重启本轮构建的桌面程序，签名与验签 → 选 191 文本/Hex 或 712 完整 JSON，填签名恢复地址，可比对预期地址；② 切签名 → 导入会话身份 → 准备 → 核对完整消息/域/地址 → 确认，可到任务中心复看；③ 链数据的 7702/Code/Storage 在窄窗口实际滚到底；④ 链数据查询交易 → 选择 ABI 分析交易 → 单目录选择对应 ABI → 分析交易，核对 Input/Events/Error。恢复须提供对应原消息或完整 Typed Data，当前范围为 EOA，不包含合约 EIP-1271 验签。
- 本轮专用 Native 进程和 9234 inspector 随验收退出，9237 Chromium / 9767 预览及其自身子进程已清理，未操作用户 9754 服务。于 2026-11-29 上午完成源代码、生产资源与本机桌面程序一致的验收版本；各实现子任务及本记录保存本地 Git，未推送。

## 2026-11-29 卡单处理需求对齐与 RPC 控制台调整

状态：新卡单工作流已实现并完成以下本机验收，保存为 `b2c09df`；末尾的编译布局调整随下一批统一构建。用户期望从 pending 交易获取完整 input，重新指定费用并进行无钥模拟/估算，最后导入原发送身份签名替换；取消为同 Nonce、0 原生币、空 data 自转。

### 本轮开始前的能力基线

- `WriteOperationPanel` 在独立交易 `submitted` / `indeterminate` 时提供加速/取消，`TransactionReplacement` 只接受费率增加百分比（默认 20%）。Native 保留原 Nonce；加速保留 to/value/input；取消改为 from 自转、value=0、input=0x；重新估算 Gas 后冻结计划，再明确确认广播。普通转账已有 Nonce/Gas/1559 或 Legacy fee/Data 覆写。
- 替换来源必须是本程序已有 Write Operation，且持有对应 nonce claim；外部钱包发出的哈希无法直接进入该路径。已有 pending 观察仅记录当前节点在观察期间提供的新哈希，不是账户 pending/queued 快照。
- 当前替换准备先要求 Session Identity；没有独立的无钥模拟结果。`transaction_rpc` 只发送 from/to/value/data，估算未明确带候选费用、Nonce、accessList 或 blockTag，不能将其描述为完整候选交易模拟。

### 本轮交互与后续增强边界

- 在「转账」中增加「卡单处理」Tab，复用 ToolLayout 和现有账户/网络选择；任务中心、交易检查、pending 观察均可把原链/RPC/哈希带入。入口接收交易哈希，或发送地址查询该节点的 pending/queued 候选；查找、诊断和模拟均不要求私钥。
- 列表显示哈希、Nonce、目标、金额、费用、pending/queued 来源、input selector；选择后展示完整 input，允许交接现有目录 ABI 参数分析。按 Nonce 明确显示前序缺口，不能把 queued 的后续交易误称为单纯低 Gas 卡单。
- 「加速」保留 sender/Nonce/to/value/input 和完整交易语义；直接输入 Gas Limit、Max Fee/Priority Fee 或 Legacy Gas Price，以 Gwei 展示，并提供 +20% 等轻量预填。保留原值/新值对照与费用上限，Gas Limit 和费率分开标注。编辑后旧模拟与确认失效。
- 「估算 / 模拟」为显式读取：展示估算 Gas、执行成功或 revert、返回 data，以及节点支持时的日志/调用证据。`eth_call` 与 `eth_estimateGas` 分别显示结果和失败原因；可选 `eth_simulateV1` 增强模拟，不能把不支持该方法误判为交易执行失败，也不能把估算 Gas 当成实际已花手续费。
- 签名身份放在核对结果之后。准备时核对身份与原 sender 相符；最后一个「确认并替换」动作完成签名和广播，继续复用 Prepared Plan / WriteOperationPanel。不是重新发送原 raw transaction：新费用对应新签名与新哈希。出现不确定广播结果时只核对任务/回执，不自动再次派发。
- 「取消」沿用同 Nonce + to=from + value=0 + data=0x，使用更高费用后走同一准备/确认流。若原发送账户有代码（包括 7702 委托），普通自转不能直接视为空执行，保留现有拒绝边界；原交易与取消交易的回执分别核对，不因取消广播成功就显示“已取消”。

### Native 接入与能力边界

- 外部交易先形成只读来源证据，封存 RPC/实测链、hash、sender、Nonce、完整交易 envelope、回执、读取区块/时间及 source digest。不得伪造成本工具已广播的 Write Operation。现有 TransactionFacts 缺 chainId/accessList/签名字段，旧记录必须重新读取完整来源，不能把缺字段当空字段。
- 接受可完整验证并无损重建的交易类型；首批按 Legacy/type 1/type 2 的完整 envelope 设计，保留 accessList、chainId 与签名来源校验。当前 signer 不具备的类型或特殊字段必须明确拒绝，不可静默删除 blob/authorizationList 等字段、把合约部署改成普通转账，或将不明类型降成 Legacy。具体支持范围以完成各类型签名/回归为准。
- 本地来源继续走已有 nonce owner 原子转移。外部来源的首次替换在写入 BroadcastIntent 时原子获取空闲 nonce claim；发现已有本地 owner 时拒绝或定位到对应任务，不能覆盖现有 owner。导入/模拟不占用 Nonce，准备失败不释放或转移任何已有 claim；后续替换继续沿本地新任务追踪。
- 查询优先提供按 hash 的可用主路径；地址池查询以 `txpool_contentFrom` 为可选能力。返回 pending/queued 状态来自当前节点，保留同 Nonce 多候选。方法不支持时显示能力缺口并允许按哈希继续；不把空列表、节点未见、观察缺口或方法不可用解释为“全网无待处理交易”。完整 `txpool_content` 仅在明确选择且有响应大小/条数预算时读取。
- 模拟默认固定一个已确认状态区块作为基准并记录其 hash/number；pending 状态作为显式选项，标明节点局部状态且可能已含原交易。queued 前序依赖不由单笔模拟推断。`eth_simulateV1` 要记录 parent block 与 validation 选项，不能静默切换模拟方法/状态。最终准备和广播前仍重验链、原回执、latest Nonce、身份、费用和余额。
- Gwei/Wei、Nonce、Gas 和 JSON 数字保持精确字符串跨 IPC；来源、模拟与替换由 Native 深模块协调，React 仅编辑/展示草稿，不通过 RPC 控制台绕过 Transaction Lab。

### RPC 控制台的调整方向

- 保留单页双栏。请求区增加不执行网络请求的「检查 / 格式化」「复制 curl」，复用现有 Native describe；当前只有点击执行后才产生检查结果和 curl，使用不便。
- 模板按账户/费用、交易排障、模拟、开发节点分组并可搜索，补 transaction/receipt、latest/pending Nonce、estimate、txpool 和 simulate 的对应模板。本轮随卡单能力将 `txpool_contentFrom` 明确归为 Read；`eth_simulateV1` 仍待独立实现、分类与验收，不能只改 UI 提示。
- 编辑请求时保留上一条执行结果，清楚显示其方法/链/RPC/时间与“当前草稿已修改”；所有确认立即失效。从既有 Operation Record 载入近期请求为草稿，载入不执行，避免再建立 collection/项目管理或第二份历史持久化。
- 从交易/input/模拟错误区送入控制台时，只预填方法、参数和连接，复用单次导航草稿。保持发送/签名方法由 Transaction Lab 负责，保留节点管理请求的明确确认；控制台作为高级排障补充，不承担卡单替换编排。

### 交付顺序与验收

1. 外部 hash 查询与完整来源校验、无钥费用草稿、call/estimate 结果，明确 unsupported/revert/not found/已入块。
2. 外部来源替换与取消、精确费用、广播前重验及 nonce 原子竞争；本地原入口复用同一草稿界面。
3. 地址 pending/queued 列表、交易/ABI/任务入口接力、可选 simulate 增强。
4. RPC 控制台请求编辑体验与上下文模板；不阻塞专用卡单工作流。

验收必须包含：外部钱包交易可处理、无钥查找/模拟、1559 双费率与 Legacy 保真、非空 accessList 保留、来源字段缺失或类型不支持拒绝、同 Nonce 多候选/前序缺口、节点不支持 txpool/simulate 的明确降级、候选交易完整参数进入模拟、原交易抢先入块、身份不匹配、Nonce claim 竞争、隐藏/改输入拒绝迟到响应、重复确认仅一次广播，以及取消只能由回执确定结果。每片独立本地 Git 提交并记录实测证据。

协议调查使用 Geth 官方 `ns-txpool` 与 `ns-eth` 文档（2026-11-29 读取）：`https://geth.ethereum.org/docs/interacting-with-geth/rpc/ns-txpool`、`https://geth.ethereum.org/docs/interacting-with-geth/rpc/ns-eth`。txpool 是节点扩展能力；simulate 可模拟调用/区块但不证明节点接受替换或最终入块，validation 开启也不含签名校验。


### 已实现与验收进度

- 新「转账 → 卡单处理」按 hash 导入外部交易，或按地址查询节点的 `txpool_contentFrom` pending/queued。来源作为独立只读 Operation，展示完整 input/selector、金额、Nonce、费用、区块和 Access List，可接 ABI 解码或既有目录 ABI 交易分析。交易检查、pending 观察和任务中心支持携带原连接导航；打开工具会关闭任务抽屉。
- 无钥预览接受精确 Gwei 费率、Gas Limit 和 latest/pending 状态选择。显式 Gas 同时进入 `eth_estimateGas` 与 `eth_call`；留空按估算增加 20%。两个结果分别持久化与展示，失败不进入准备。latest 固定区块号并复核 hash；pending 显示节点临时状态。建议费率为原费率增加 20%，仍可直接编辑，节点是否接受替换由实际响应决定。
- 最后导入原 sender 的 Session Identity，经既有 Write Preparation/Prepared Plan 明确确认后签名与广播。加速保留 type 0/1/2、chainId、sender、Nonce、to/value/input 和有序 Access List；取消保持类型与 Nonce、改为零金额空数据自转并清空 Access List。取消拒绝有代码的发送账户。来源须重建交易 hash 并恢复 sender；不支持 type 3/4、部署或缺失签名/envelope 字段的来源，拒绝隐式降型。
- source/preview 不占 Nonce。外部首次替换在 BroadcastIntent 同一事务中认领空闲 Nonce；已有本地任务只在来源 hash/完整交易/状态一致时转移 owner。准备和广播前复核回执、latest Nonce、身份、余额、费用及完整模拟候选。重复确认不会重广播，indeterminate 只核对；替换任务可单独查看原交易回执。
- Native 沿现有 Engine、RPC/签名 owner、记录和 Tauri 边界扩展；没有新增 provider、签名 SDK 或持久化身份库。protocol 14 / schema 19，新增 capability `evm-transaction-rescue`。新增 envelope/外部来源字段仅在存在时序列化，旧计划的 JSON 与 digest 保持不变。
- UI 的参数、网络与身份变更使旧确认失效；切页或卸载拒绝迟到的准备/身份响应，已提交 Operation 保留。未知 IPC 结果复用当前准备 claim，防止另建重复请求。原始 RPC 控制台顺带修复编辑草稿后隐藏/卸载仍可能派发的生命周期问题，已单独保存 `43c9b5d`；本节的控制台改版仅为下一轮方案。
- 冻结生产前端浏览器验收完成：96/96 滚轮/溢出、16/16 准备确认入口可达、console error 0；覆盖 1440/650×600、亮暗、type 1/type 2 加速、取消及真实 Native HTTP 测试 DTO，source/preview/prepared 两栏。160 张截图和报告位于 `/tmp/blockchainkit-rescue-visual/`。此项使用合成 IPC，不代替真实签名/广播验收。最终入口 SHA-256：`9e3abf03e8382cb6d9c2596ab76d99d1352b79fee0273888fcd044e8433a874a`。
- 本轮有意保留的后续范围：`eth_simulateV1` 多调用/日志增强、整池 `txpool_content`、Nonce 前序缺口的专用诊断、池列表的更完整摘要与原/新费用对照。本轮已有 pending/queued、latest/pending Nonce 与完整单交易证据，不推断 queued 的前序依赖；不把不支持池查询解释为无卡单。RPC 控制台分组模板、离线检查/复制、历史草稿与保留上次响应尚未实施。

- 真实 Linux/WebKit + Native IPC + 独立 Anvil 验收通过：随机临时身份、type 2 非空 Access List 外部来源、精确 8/4 Gwei 与 70000 Gas 预览、身份不匹配/未确认/错误 digest 拒绝、加速广播、重复执行幂等、本地 owner 转移到取消交易、矿后回执确认及 nonce 消耗后拒绝旧预览。实际 UI 从任务记录带入原连接，完成无钥预览、身份导入和准备确认，私钥输入清空。Anvil 的账户池方法返回 -32601，结果明确为 Unsupported，未阻塞已知 hash 流程；成功池响应由 HTTP fixture 覆盖。
- 真实节点验收报告 `/tmp/blockchainkit-rescue-validation/native-results.json`，隔离数据目录 `/tmp/blockchainkit-rescue-validation/native-20261129-115636/`，清理报告 `native-cleanup.json`。仅独立 loopback Anvil 接受随机临时身份的测试广播，没有外部链调用；专用 Anvil、桌面和 inspector 均已退出，用户 9754 服务未操作。此结果不代表公共 RPC、Windows/macOS 或正式安装包验收。
- 前端全量实际覆盖 78 文件 / 392 项通过：首轮 76 文件 / 386 项通过，但 TextFileImport 与 Base64Decoder 两个 worker 启动超时；随后单 worker 复跑这两个文件 6/6 通过，无产品代码变更。日志 `/tmp/blockchainkit-rescue-full-ui.log`、`rescue-ui-worker-rerun.log`。全仓 ESLint、最终 Vite 和 Tauri custom-protocol 调试构建通过，保留既有 Browserslist 数据与大 chunk 警告；本机程序于 2026-11-29 11:56（Asia/Shanghai）生成。

- Engine 全量轮次 345 passed / 1 failed / 8 ignored，唯一失败为新增迁移 fixture 的 request UUID / digest 不符合现有校验；修正 fixture 后迁移 22/22，通过覆盖合计 346 项。Engine strict Clippy 通过；随后 Source/Preview payload 装箱不改变 JSON，再验 fixtures/migrations/rescue 56/56。日志 `/tmp/blockchainkit-rescue-{engine-final,migration-tests,engine-clippy,final-focused-tests}.log`。按用户减少反复编译的要求，装箱后的 Tauri Clippy 与桌面重建并入下一批最终验收，不把已有桌面二进制说成与该内存布局修改完全一致。

## 2026-11-29 调试能力整批接入

状态：`COMPLETE`。本批实现、统一测试、最终生产资源与 Linux 桌面验收已完成（2026-11-29，Asia/Shanghai）。两个执行者按模块并行，统筹者完成接口、交叉审查与构建收口。保留单 ABI 目录与 Native Core 权威，不增加项目管理。

- 执行者 A：交易/模拟 callTracer 调用树、ABI 目录候选与歧义展示、State Overrides、Foundry 部署候选。执行者 B：Storage 槽位计算器、Raw Signed Tx 离线解析、CREATE/CREATE2。统筹者：RPC 本地节点快捷操作/15 条会话历史/结果精确展示、全局快捷入口与非秘密地址标签、中央协议/版本接线。
- 本地节点快捷操作将按钮点击本身作为对指定动作的一次授权，仅支持 Native 构造的有限动作并核验 loopback 与实际本地链身份。原始未知/远端节点管理方法继续审核，禁止增加独立 unsafe 开关；保留 durable claim、执行记录与不确定结果，不自动重发。
- 实施期只做必要定向检查，不由各执行者分别跑全量测试、Clippy 或打包。中央接口接齐后集中 Rust 检查；源码冻结后执行一次全量 UI/Rust、lint/fmt/Clippy、最终前端/桌面构建与组合浏览器/隔离 Anvil 验收。发现问题只复跑受影响范围，避免因工具启动重复验证已通过范围。
- ABI selector 候选可能冲突，保持明确歧义；State Override 依赖节点能力，不支持时不静默移除；Raw Tx 本地校验限于字节、签名和字段，不能证明链上实际执行。


#### 本批实现收口（2026-11-29，已验收）

- Native 协议升至 15，SQLite schema 升至 20；新增 call-debug 计划/结果和按链地址标签表，旧版本拒绝打开新记录。未增加生产依赖。
- 调用树复用 finite read lifecycle，保存完整原始 trace，区分代码地址与执行上下文；显示 CALL/DELEGATECALL/STATICCALL、Gas、失败路径及显式 ABI 绑定的 input/output/revert。目录 selector 索引冻结进计划，未绑定调用保留最多 16 个来源候选与总数，选择后需显式重新查询；树投影最多 256 帧/32 层，超限保留原始证据。
- eth_call / debug_traceCall 支持 balance、nonce、code、stateDiff 覆盖，最多 16 个地址/256 个槽位；覆盖不会进入真实写计划，不支持时保持节点错误。Foundry run-latest 部署候选在采用前重新核验链与文件摘要，仅填地址/ABI 草稿，不保存 Contract Target。
- Storage 折叠计算器支持 1–2 层 address/uint256/bytes32 mapping、动态数组 packed 或显式多槽布局、ERC-7201，并可填入后显式查询。返回完整存储字与 byte/bit offset，不推测结构体布局或数组长度。
- CodecTools 增加离线 Raw Signed Tx 与 CREATE/CREATE2。Raw Tx 接受 canonical Legacy/type1/2/3/4 交易本体，恢复外层 signer，并显示 7702 authorization signer；拒绝尾随字节、非规范编码、无效/高 s 外层签名以及 4844 sidecar 网络包装。不广播、不落盘 raw 草稿，解析后/隐藏时清空输入，大 calldata 延迟展开。签名恢复不证明余额、nonce、授权可执行性、KZG 或链上收录。
- RPC 本地快捷条提供精确 ETH 余额、slot/value、快进、Mine、Snapshot/Revert。会话历史仅保存最多 15 个 durable Operation ID 引用；切节点可保留来源响应并固定对照。Native 精确格式化 JSON，hex tooltip 同时显示 JSON 路径与十进制。未知请求仍明确审核；快捷条仅对无凭据 loopback、实际链 31337/1337 直接按按钮授权。
- RPC 丢 IPC 回复时按实际连接、规范方法/参数复用 request claim，通用/快捷入口一致，改其它草稿不丢未决 claim；未决上限 32。Snapshot 按节点/链隔离，成功 reset 或失效 revert 清除对应缓存。
- Ctrl/Cmd+K 支持工具名、地址、交易 hash 与长 hex，目标面板仍使用 Native 校验；明确读入口可执行查询，签名/广播不随 handoff 授权。非秘密地址标签由 SQLite 保存，按链隔离、最多 256 条；地址输入支持下拉与唯一 @标签，trace/交易结果展示标签。
- 源浏览器首轮已通过宽屏亮色 Storage/Raw/CREATE/CREATE2 的 8 项滚动及 8 项操作检查；RPC lazy import 遇开发服务器/FUSE I/O 停顿，未得到业务断言。已停止自有临时开发服务，保留现场；余下矩阵改用统一生产资源，用户 9754 服务未操作。完整测试、严格检查、最终桌面与真实 Native 验收结果继续回填本节。


#### 本批最终验收与交付

- 保存两片本地 Git：`5f99971`（Native call trace、State Overrides、Foundry、本地 EVM 计算与 RPC/标签接口）、`9838a59`（面板、导航、RPC 工作台和回归）；本验收记录另存文档提交。未推送，未改变单 ABI 目录或恢复项目管理。
- Engine 全量初轮 371 passed / 1 failed / 8 ignored。唯一失败是旧 ABI 扫描断言不再允许出现 `balanceOf`；改为核对公开 selector 索引且仍禁止泄漏 ABI 正文、inputs、outputs 后，定向 lib / abi_directory / transaction_debug 共 73/73 通过，合并覆盖 372 项通过、8 项按原条件忽略。Engine/Tauri strict Clippy、fmt、全仓 ESLint及最后新增测试的窄 lint通过；提交白名单、秘密模式和 whitespace 检查通过。日志 `/tmp/blockchainkit-debug-final-engine.log`、`/tmp/blockchainkit-debug-native-fixed.log`、`/tmp/blockchainkit-debug-engine-clippy-fixed.log`、`/tmp/blockchainkit-debug-final-tauri-clippy.log`、`/tmp/blockchainkit-debug-final-lint.log`、`/tmp/blockchainkit-debug-lint-final-delta.log`。
- 前端完整 84 文件 / 425 项通过（122.02s），包括重复同地址 handoff、隐藏迟到响应、16 个 Trace ABI 绑定容量和壳层懒导航。原仓库位于 NTFS/FUSE，首轮 fork worker 与单文件 thread 探针在文件读取时停滞，未执行部分断言；不把环境中止计为通过。复制同版本 Node、运行时依赖及项目文件到原生文件系统后，逐文件 SHA-256 校验，保留测试隔离与原断言，2 文件 33 项 pilot及全量通过。排除依赖文档时误跳过 History 运行时文件的副本问题已补齐校验；未改生产依赖/测试超时。236 个项目文件在测试后再次与源码/manifest三方一致，绑定 `9838a59`。证据 `/tmp/blockchainkit-ui-nativefs-full.log`、`/tmp/blockchainkit-frontend-validation-ddqc19fq-evidence/`、`/tmp/blockchainkit-debug-source-acceptance.json`。
- 最终 Vite 生产构建在同一哈希一致副本完成，61 个产物文件回拷并校验；`dist/index.html` SHA-256 为 `8bad0e65a787aaf87e8ba62e769d9c54f24ccb6f0bf23b52df78379b797a56f2`。保留既有 Browserslist 数据/大 chunk 提示及部分 React act 测试提示，不将它们记为失败。Tauri custom-protocol 调试构建成功；构建父进程在 Cargo Finished 后收到 TERM、未保存完成 marker，因此以未改源的同一命令确认缓存构建退出 0（没有重新编译）。日志 `/tmp/blockchainkit-debug-vite-nativefs.log`、`/tmp/blockchainkit-debug-desktop-build.log`、`/tmp/blockchainkit-debug-desktop-completion.log`，产物清单 `/tmp/blockchainkit-debug-{dist,desktop}-manifest.json`。
- 本机桌面产物 `src-tauri/target/debug/blockchainkit`，生成时间 **2026-11-29 13:35:33 Asia/Shanghai**，SHA-256 `90fc037e6e74d441062fefb69bc6ecfb5c6fbe0fd9f81bc90befc1d6776d2743`。以下两组真实桌面验收使用此产物；未将旧桌面程序作为本批证据。
- 浏览器合计 64/64 滚轮到底/无横溢出检查、76/76 功能断言、console error 0，覆盖1440/650宽度与明暗主题。B为48项布局+40功能（保留早期源视图8项，最终生产资源补40项）；A为最终生产资源16项布局+36功能。覆盖Storage计算/填槽、Raw清空/延迟详情、CREATE/CREATE2、RPC历史/claim复用、状态覆盖精度、Foundry草稿、调用树失败路径及ABI候选绑定重查。证据 `/tmp/blockchainkit-local-evm-browser/{report.json,ACCEPTANCE.md}` 与 `/tmp/blockchainkit-call-trace-validation/{browser-report.json,acceptance-summary.md}`。浏览器Native IPC为合成fixture；实际RPC由下述桌面验收独立证明。
- 真实 Linux/WebKit + Native IPC + 独立 Anvil：B **14/14组**通过，含本地mapping/ERC-7201/packed数组、CREATE/CREATE2向量、Raw签名恢复/拒绝尾随与sidecar、按链标签CRUD和实际UI别名、Ctrl+K只填草稿、精确余额/slot、Snapshot/Revert/时间/出块、同claim只执行一次、实际链核验、15条历史、精确JSON tooltip、实际31337快捷Mine与Raw输入清空；raw字节不进入Operation记录。证据 `/tmp/blockchainkit-local-evm-native/{native-results.json,native-cleanup.json}`。
- 真实调用树/状态覆盖 **6/6组**通过：隔离节点部署 CALL→DELEGATECALL→STATICCALL，区分代理执行上下文与代码地址；失败交易保留原始树并按显式绑定解码 `Denied(uint256)`；eth_call/debug_traceCall覆盖返回42而链上原slot仍为0；拒绝重复覆盖地址；Foundry真实run-latest采用前核验，错链/文件变更拒绝；WebKit任务中心失败路径切换不会重新执行网络请求。证据 `/tmp/blockchainkit-call-trace-validation/{native-results.json,native-cleanup.json}`。测试部署和广播仅发生在隔离loopback Anvil，所有专用桌面、节点、Chrome及静态服务均已退出，用户9754服务未操作。
- 本轮范围之外仍保留：卡单救援的 `eth_simulateV1`、type3/4/部署替换和整池导入；Raw解析不广播、不可证明业务执行或KZG；节点不支持trace/overrides时保留错误；Foundry列表仅填草稿，不生成目标库；RPC常用片段跨会话收藏未实现（本轮为15条会话历史）。未声称公共RPC、Windows/macOS或正式安装包已经实测。
- 手工入口：① 合约交互选择ABI目录后看「调用树」和State Overrides；交易hash可从链数据或Ctrl+K送入目录ABI分析；② 链数据→Code/Storage展开槽位计算器；③ 编码与哈希→Raw Signed Tx或CREATE/CREATE2；④ 辅助工具→RPC控制台展开Anvil快捷条，使用15条历史、固定对照与hex提示；⑤ Ctrl/Cmd+K输入工具/地址/hash，搜索地址标签可维护按链别名。
