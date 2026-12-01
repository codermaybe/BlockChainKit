# BlockchainKit

BlockchainKit is a desktop interaction toolkit for EVM and Solana workflows. It uses React + Vite for the frontend and Tauri v2 for the desktop shell.

BlockchainKit 是一个面向 EVM 与 Solana 工作流的桌面交互工具箱。前端使用 React + Vite，桌面端使用 Tauri v2。

Repository / 代码仓库：https://github.com/codermaybe/BlockChainKit

## Features / 功能

- EVM balance and data queries: native balance, contract reads, Explorer API, unit conversion
- EVM transactions: session signing identities, reviewed transfers, chain data
- EVM advanced tools: transaction history, contract event listener
- Generic contract interaction from a single ABI directory, files, or presets; searchable function signatures and selectors; transaction input, event and revert decoding
- Local ABI codec: Cast-style signatures, custom parameter rows, calldata/parameters/return values, bidirectional editing
- Batch workflows: frozen balance checks, token transfer, selected-chain network/Gas queries
- Solana tools: genesis-verified SOL/SPL/Token-2022 balance batches
- Shared capabilities: RPC settings, Explorer API key, durable task center, masked sensitive inputs

- EVM 余额与基础查询：原生余额、合约查询、Explorer API、单位换算
- EVM 交易：会话签名身份、固定计划转账、基础链数据
- EVM 进阶工具：交易历史、合约事件监听
- 通用合约交互：扫描一个 ABI 目录，兼容 Foundry/Hardhat 产物、单文件及预设；支持按函数签名和 selector 搜索，以及交易 Input、Event 与回滚数据解码
- 本地 ABI 编解码：Cast 风格签名、自定义参数行、调用数据/纯参数/返回值、双向编辑转换
- 批量任务：固定批量余额检查、批量转账、所选链网络/Gas 查询
- Solana 工具：genesis 核验后的 SOL/SPL/Token-2022 余额批次
- 全局能力：RPC 配置、Explorer API Key、持久化任务中心、敏感输入脱敏

## ABI directory / ABI 目录

Build contracts with your usual Foundry or Hardhat workflow, then enter the absolute output directory in **Contract Interaction → ABI directory** and scan. The workbench recursively reads existing JSON artifacts in that directory; it does not execute configuration or build scripts. Search by contract name, source, or artifact path and explicitly select the file to use. The deployed contract address stays in its own field.

Functions show their read/write status, canonical signature and 4-byte selector. Search by name, signature or selector and copy the selector to compare it with a block explorer. Editing or refreshing the directory, or selecting another file, invalidates the previous call draft and unexecuted confirmation. Stale or unreadable files report errors. Presets, pasted ABI arrays and single-file imports remain in the secondary source controls. Directory scans are temporary; no project registry or saved targets are required.

Enable **Watch** to refresh the ABI directory after compiler output changes. Watch mode follows the active workbench; refreshed artifacts invalidate unexecuted call and signing drafts. **Resolve implementation** reads the selected RPC at one pinned block, identifies supported proxy/delegation targets, and compares their deployed runtime with explicitly selected local artifacts. Exact or compiler-reference-masked matches are candidates, not ABI ownership proofs; applying an ABI never changes the original call destination.

In **Transaction debug**, provide the network, focused contract address, an explicitly selected directory ABI and a transaction hash. Input and receipt logs are decoded against that ABI; other emitters and ambiguous or incompatible layouts remain explicit errors with raw evidence. A failed receipt alone does not reveal the revert reason. **Get revert data** explicitly requests a bounded `debug_traceTransaction` with `callTracer`; unsupported nodes leave the existing input and event evidence available. This is original transaction tracing, not an `eth_call` replay. Decoding does not prove that a local artifact matches the deployed bytecode or identify a Solidity source line. Each analysis freezes its ABI and evidence in an Operation record; changing the draft labels the prior result as historical, and records remain available after restart.

先用日常 Foundry 或 Hardhat 工作流编译合约，再在 **合约交互 → ABI 目录** 填入产物绝对目录并扫描。工作台递归读取该目录内已有的 JSON 产物，不执行配置或构建脚本。按合约名、来源或产物路径搜索后，显式选择要使用的文件；部署地址独立填写。

函数同时展示读写状态、完整规范签名与 4-byte selector，支持按名称、签名或 selector 搜索和复制，方便与区块浏览器比对。编辑或刷新目录、改选文件都会使旧调用草稿及未执行确认失效；文件过期或不可读时明确报错。预设、粘贴 ABI 数组及单文件导入保留在次要入口。扫描仅保留当前会话快照，无需管理项目或保存常用目标。

启用 **监听** 后，编译产物变化会刷新 ABI 目录；监听随工作台活动状态释放，产物刷新会使尚未执行的调用与签名草稿失效。**解析实现** 在所选 RPC 的固定区块读取受支持的代理或委托目标，并与所选本地产物的 deployed runtime 比较。精确匹配或按编译器引用范围屏蔽后的匹配都只是候选，不是 ABI 归属证明；采用实现 ABI 不会改变原始调用地址。

切换到 **交易调试**，填入网络、关注合约地址、目录中明确选定的 ABI 和交易哈希，即可查看 Input 与回执事件解码。其他合约发出的日志、歧义签名及不匹配的数据布局会明确报错并保留原始证据。失败回执本身不包含回滚原因；点击 **获取回滚数据** 才会有界请求 `debug_traceTransaction` 的 `callTracer`，节点不支持时仍保留已有 Input 和 Events。此处取证来自原交易追踪，不使用 `eth_call` 重放代替。解码不能证明本地产物与部署字节码一致，也不提供 Solidity 源码行定位。每次分析将 ABI 与证据固定进 Operation 记录；输入变化后旧结果标为历史分析，重启后仍可从任务记录查看。

## Advanced debugging / 进阶调试

- **Storage layout** uses compiler `storageLayout` to resolve variable paths, mapping keys, array indices and packed scalar values. Enable that compiler output before rebuilding; ABI alone does not describe private storage. Raw layout input is available when the selected artifact does not contain it. All reads use the selected RPC; no configuration or build script is executed.
- **Simulate V1** uses the node's `eth_simulateV1`; **State diff** uses `debug_traceCall` with `prestateTracer`. These are remote, read-only simulations, not an embedded local EVM. Unsupported methods remain visible errors and never trigger endpoint probing or fallback execution. State diff shows account and storage changes; a Transfer event is evidence of an emitted event, not proof of a token balance change. Large responses stay in managed artifacts and changes are paged into the view.
- **Local tools** include custom-decimal conversion, checked uint256 arithmetic, signed integer conversion, general RLP encoding/decoding, signature components, and ephemeral HD address derivation. EIP-7702 authorization signing uses the reviewed signing workflow, never broadcasts, and warns about chain ID zero. Vanity searches are bounded and cancellable; generated private keys stay in the process session and must not be used for valuable assets without an independently trusted generation process.
- **Ctrl/Cmd+K** reads clipboard text only when explicitly invoked and suggests destinations. It does not monitor the clipboard, select an ABI without review, or authorize transactions.

- **存储布局** 使用编译器的 `storageLayout` 解析变量路径、Mapping Key、数组下标及紧凑存储的标量值。须先开启编译输出并重新编译；仅有 ABI 无法描述私有存储。产物不含布局时可输入原始布局。读取仅使用所选 RPC，不执行项目配置或构建脚本。
- **Simulate V1** 调用节点的 `eth_simulateV1`；**状态差异** 使用 `debug_traceCall` 的 `prestateTracer`。两者均为远端只读模拟，不是内置本地 EVM。节点不支持时保留错误，不自动探测节点或降级重跑。Diff 展示账户及槽位变化；Transfer 日志不等于代币余额变化证明。大响应留在受管理工件中，变化列表分页展示。
- **本地工具** 增加自定义精度换算、溢出检查的 uint256 运算、有符号整数转换、通用 RLP、签名分解及临时 HD 地址派生。7702 授权沿用审核后的签名流程，不广播，并提示零 Chain ID 风险。靓号搜索有上限、可取消，生成私钥仅留会话；未经独立可信的生成流程核验，不应用于高价值资产。
- **Ctrl/Cmd+K** 仅在显式调用时读取剪贴板并推荐去向，不持续监听剪贴板、不未经审核选择 ABI，也不授权交易。


## Tech Stack / 技术栈

- React 19.3
- Vite
- Tauri 2
- Rust Native Core with Alloy (RPC, operation execution, signing and transaction broadcast)
- Ant Design
- Vitest
- ESLint

## Project Layout / 目录结构

```text
src/
  components/
    kit/                   # App shell, sidebar, topbar, design primitives
                           # 应用框架、侧栏、顶栏、设计基础组件
    features/
      evm/
        advanced/          # Transaction history, event listener
                           # 交易历史、事件监听
        balance/           # EVM balance and Explorer queries
                           # EVM 余额与浏览器 API 查询
        tools/             # EVM utilities such as unit conversion
                           # EVM 小工具，例如单位换算
        wallet/            # Session transfer and fixed chain data queries
                           # 会话身份转账、固定链数据查询
      batch/               # Fixed balance, transfer, network/Gas workflows
                           # 固定余额、转账、网络/Gas 工作流
      solana/              # Solana fixed balance queries
                           # Solana 固定余额查询
    shared/                # Reusable UI and workflow components
                           # 共享 UI 与工作流组件
  config/                  # Navigation, chains, ABI presets, categories
                           # 导航、链配置、ABI 预设、日志分类
  hooks/                   # Reusable React hooks
                           # 复用 React hooks
  lib/                     # Theme and i18n providers
                           # 主题与国际化 Provider
  native/                  # The only frontend-to-Tauri boundary
                           # 前端唯一的 Tauri 边界
  services/                # Explorer presentation helpers (Native execution)
                           # Explorer 展示辅助模块（Native 执行）
  state/                   # App settings and task log state
                           # 全局设置与任务日志状态
  utils/                   # Shared utilities
                           # 通用工具
src-tauri/                 # Tauri composition root and Native Core adapter
                           # Tauri 组合根与 Native Core 适配层
crates/engine/             # Rust authoritative execution, persistence and signing
                           # Rust 权威执行、持久化与签名实现
scripts/                   # Release and metadata sync scripts
                           # 发版与元数据同步脚本
.github/workflows/         # CI, nightly artifacts, release workflows
                           # CI、夜间构建、正式发布工作流
docs/                      # Architecture and task notes
                           # 架构与任务文档
```

The Native Core migration is in progress. Account/ABI and generic RPC reads use the Rust Operation engine. Native balance batches freeze address lists, reserve bounded concurrency and retain independent metadata/results without guessing token decimals. The task center reloads durable records, shows paged traces and supports cancellation and receipt checks. Native transfers, native/ERC20 transfer batches and contract writes now use session-only signing identities, immutable Rust-prepared plans, durable broadcast intent, nonce ownership and explicit receipt reconciliation. Bounded event observations now use serialized Native HTTP polling and durable checkpoints. Restart leaves them dormant; explicit continuation creates a linked operation with the committed cursor and remaining budget. Write preparation has its own durable read record, linked frozen write and RPC evidence; failed quotes remain inspectable. Explorer balance/history now run as bounded durable Rust operations through Etherscan V2; credentials are bound to Native session profiles and shared settings contain only public URLs/preferences. Restart requires rebinding credentials. Solana SOL/SPL/Token-2022 balance batches now run through independent Rust HTTP adapters with genesis verification, exact quantities and durable per-address records. Legacy wallet creation/recovery, bulk key export and Solana vanity tools have been removed under ADR-0010/0006, along with their JS secret handlers and obsolete task queues. ABI function/event descriptions and exact Wei/Gwei/Ether conversion now use bounded local Rust tools. The legacy React block-scanning history path is removed; history uses the durable Explorer operation. JS chain/key SDK dependencies are removed. Network/Gas and account queries now use fixed Native groups, verified network identity, exact quantities and durable per-child failures. View cleanup rejects late replies and clears signing drafts; build environment injection is disabled. Public RPC URLs come from runtime settings and credentials stay in Native sessions. M05 is complete with CLI/offline evidence; M06 CI and packaged desktop/platform verification remain pending. Multi-source ERC20 aggregation is excluded from the initial workbench under ADR-0004. See [the active migration plan](docs/plan/implementation-map.md) for verified checkpoints and remaining work.

Native Core 迁移正在进行。账户/ABI 与通用 RPC 查询已进入 Rust Operation 引擎；批量余额查询由 Native 固定地址列表并有界执行，元数据失败时不会猜测代币精度。任务中心支持持久化记录重建、Trace 分页、取消与回执核对。单笔原生币转账、原生币/ERC20 固定转账批次与合约写入已接入会话签名身份、Rust 固定计划、持久化广播意图、nonce 归属及显式回执核对。事件观察已接 Native 有界 HTTP 轮询与持久化检查点；重启后保持休眠，显式继续创建关联新任务并继承游标与剩余预算。交易准备已拥有独立持久化读取记录、关联的固定写计划及 RPC 诊断证据，失败报价也能重建。Explorer 余额/历史已接 Rust 有界持久化读取及 Etherscan V2；连接凭据独立绑定到 Native 会话，共享设置只保存公开 URL 与偏好，重启需重新绑定。Solana SOL/SPL/Token-2022 余额批次也已进入独立 Rust HTTP、genesis 身份核验、精确数量和持久化逐地址记录。依据 ADR-0010/0006，旧钱包创建/恢复、批量密钥导出与 Solana 虚荣地址入口已移除，JS 秘密处理及孤立队列一并删除；ABI 方法/事件描述与精确单位换算已改为 Rust 有界本地工具；旧 React 区块扫描历史路径已移除，历史查询使用持久化 Explorer Operation，JS 链/密钥 SDK 依赖已清除；网络/Gas 与账户查询已接固定 Native 读取组、网络核验、精确数量和持久化逐项失败；异步视图拒绝迟到回复并清理签名草稿，构建环境注入已关闭，公开 RPC 由运行时设置提供、凭据仍在 Native 会话；M05 全部 CLI/离线验收完成，M06 CI 与桌面打包/平台核验待执行；依据 ADR-0004，初期工作台不包含多身份 ERC20 归集。真实进度与证据见[当前迁移计划](docs/plan/implementation-map.md)。

## Requirements / 环境要求

- Node.js >= 20.19.0
- npm >= 9
- Rust stable toolchain (1.92 or newer)
- Tauri platform dependencies

Linux packaging requires GTK/WebKit dependencies. The GitHub Actions Tauri workflows install the required Ubuntu packages.

Linux 打包需要 GTK/WebKit 依赖。GitHub Actions 中的 Tauri workflow 已包含 Ubuntu 依赖安装步骤。

## Local Development / 本地开发

Install dependencies / 安装依赖：

```bash
npm install
```

Start Vite / 启动 Vite：

```bash
npm run dev:vite
```

Start Tauri desktop development mode / 启动 Tauri 桌面开发模式：

```bash
npm run tauri:dev
```

The Vite dev server uses port `9754`, matching `src-tauri/tauri.conf.json`.

Vite 开发端口固定为 `9754`，与 `src-tauri/tauri.conf.json` 保持一致。

## Verification / 验证

Every push and release verification uses the same non-build preparation command; it checks application version consistency, release-tool tests and frontend lint without changing files, installing dependencies or compiling. / 每次 push 与发布校验共用同一个非编译准备命令：检查应用版本一致性、发布工具测试和前端 lint，不修改文件、不安装依赖、不编译。

```bash
npm run verify:prepare
```

For the full frontend gate, `npm run verify:ci` installs the locked dependencies, runs the shared preparation, frontend tests and Vite build. Rust tests and native checks are additional CI gates, not part of the local pre-push hook. / 完整前端门禁可运行 `npm run verify:ci`：安装锁定依赖、执行共享准备、前端测试和 Vite 构建。Rust 测试及 native 检查是额外的 CI 门禁，不放入本地 pre-push。

Individual commands / 单独命令：

```bash
npm run lint
npm test
npm run build:vite
```

Build desktop bundles / 构建桌面安装包：

```bash
npm run tauri:build
```

## CI/CD

GitHub Actions workflows / GitHub Actions 工作流：

- `.github/workflows/ci.yml`: PR and `main`/`master` push checks (versions, lint, frontend tests/build, Rust engine tests). / PR 及 `main`/`master` push 的检查（版本、lint、前端测试/构建、Rust 引擎测试）。
- `.github/workflows/tauri-nightly.yml`: manually requested development installers; no release or duplicate automatic desktop build on every push. / 按需手动构建开发安装包，不创建 Release，不在每次 push 重复构建桌面包。
- `.github/workflows/tauri-release.yml`: Release Please maintains the release PR; merging it creates the version tag and a **draft** release, then runs CI gates and desktop builds through same-workflow `needs`/reusable workflow calls—not a bot-created tag push. Manual Actions recovery takes the existing release tag as input. / Release Please 维护发版 PR；合并后创建版本 tag 和 **draft** release，再通过同工作流的 `needs`/可复用工作流调用执行 CI 门禁与桌面构建，不依赖机器人 tag push 触发。手动恢复 Actions 时输入已有发版 tag。

Release builds run a parallel matrix: Windows x64 NSIS, Linux x64 deb + AppImage, macOS Intel dmg, and macOS ARM64 dmg. Only after all checks and all four builds succeed is `SHA256SUMS` generated for the release assets. Dependency caches and a single frontend build reused across platforms (bound to the release commit) avoid repeated work; Cargo keeps its default parallelism without a hard-coded core count. These are build design choices, not measured speedup claims. / 发版矩阵并行构建 Windows x64 NSIS、Linux x64 deb + AppImage、macOS Intel dmg 和 macOS ARM64 dmg。所有检查和四个构建全部通过后，才为发布附件生成 `SHA256SUMS`。CI 缓存依赖，前端只构建一次并绑定发版 commit 跨平台复用；Cargo 使用默认并行策略，不硬设核数。这些是构建设计，并非实测提速结论。

Optionally configure GitHub App secrets `RELEASE_APP_ID` and `RELEASE_APP_PRIVATE_KEY` to let release PR events start CI automatically. Without them, enable Actions PR creation first, then manually dispatch **BlockchainKit CI**, choosing the release PR's head branch in **Use workflow from** after lockfile preparation finishes. Bot PR events created with `GITHUB_TOKEN` do not start CI; approving a run does not create a missing run. Check the verified SHA matches the latest PR head and do not merge before required checks pass. / 可选配置 GitHub App secrets `RELEASE_APP_ID` 和 `RELEASE_APP_PRIVATE_KEY`，让发版 PR 自动运行 CI；未配置时先开启 Actions 创建 PR，再在锁文件准备完成后手动运行 **BlockchainKit CI**，在 **Use workflow from** 选择发版 PR 的源分支。`GITHUB_TOKEN` 创建的机器人 PR 事件不会自动触发 CI，Approve 不能补出未创建的运行。核对验证的 SHA 等于最新 PR head，必需检查通过前不可合并。

The GitHub App needs repository Contents, Pull requests and Issues read/write permissions. Enable Actions PR creation and require CI before merging. macOS uses the optional `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` secrets for Developer ID signing/notarization; absent credentials, builds use ad-hoc signing only. Windows currently builds unsigned installers. / GitHub App 需本仓库 Contents、Pull requests、Issues 读写权限；开启 Actions 创建 PR 并要求 CI 通过后才能合并。macOS 可配置上述 Apple secrets 完成 Developer ID 签名和公证；缺少凭据时仅做 ad-hoc 签名。Windows 当前生成未签名安装包。

Local Cargo already compiles independent crates in parallel; this repository does not force a larger `jobs` value or change release optimization/codegen flags. On memory-constrained machines, try `CARGO_BUILD_JOBS=4 npm run tauri:build -- --no-bundle` to limit concurrent compiler memory use. A lower job count can avoid swapping but is not guaranteed faster; preserve the existing linker and never run two builds against the same target directory to accelerate one build. / 本机 Cargo 已默认并行编译独立 crate；仓库不硬设更大的 `jobs`，不改 release 优化/codegen 参数。内存紧张时可用上述命令限制并发，减少换页风险，但不保证更快；保留现有链接器，不要同时启动两个共用 target 的构建来加速一次编译。

The project uses Husky for a read-only `pre-push` hook: after `npm install`, `git push` runs `npm run verify:prepare`. Full frontend and Rust checks run in GitHub Actions and must pass before release; passing the local hook alone does not establish release readiness. / 项目使用 Husky 的只读 `pre-push` hook：执行过 `npm install` 后，`git push` 会先运行 `npm run verify:prepare`。完整前端与 Rust 检查由 GitHub Actions 执行，发版前必须通过；本地钩子通过不代表具备发布条件。

## Versioning and Releases / 版本与发版

`package.json` is the canonical application version; Tauri reads it via `"version": "../package.json"` in `src-tauri/tauri.conf.json`. Release Please uses the Node strategy to update root `package.json` and `package-lock.json`, and synchronizes `src-tauri/Cargo.toml` (`package.version`) plus the corresponding Cargo lockfile in the release PR. `crates/engine` retains its independent internal version. / 应用版本唯一来源是 `package.json`；Tauri 通过 `src-tauri/tauri.conf.json` 中的 `"version": "../package.json"` 引用它。Release Please 使用 Node 策略，在发版 PR 内更新根目录 `package.json`、`package-lock.json`，并同步 `src-tauri/Cargo.toml` 的 `package.version` 及对应 Cargo 锁文件。`crates/engine` 保留独立内部版本。

The public release baseline in `.release-please-manifest.json` records the last published version; application metadata may name the next unreleased version. Updating metadata does not publish a release or move an existing tag. Future bumps belong to Release Please PRs; checks compare metadata dynamically and never encode the expected current version. / `.release-please-manifest.json` 记录上次已发布版本；应用元数据可以表示下一未发布版本。更新元数据不等于发布，也不移动已有 tag。后续版本提升统一交给 Release Please PR，校验动态比较元数据，不硬编码当前版本。

Release procedure / 发版步骤：

1. Review the Release Please PR, including version, changelog, and lockfile changes; merge only after required checks pass. / 审阅 Release Please PR 的版本、变更日志与锁文件；必需检查通过后再合并。
2. Merging creates the tag and draft release, then CI gates and the four-platform build matrix run as described above. Wait for every job and `SHA256SUMS`; a draft is not a published release. / 合并后创建 tag 与 draft release，再执行上述 CI 门禁和四平台矩阵；等待全部任务与 `SHA256SUMS` 完成，draft 不等于已发布。
3. Download the intended installers and checksums, verify hashes, and perform local installation/launch smoke tests on the supported platforms. / 下载对应安装包与校验文件，校验哈希，并在受支持平台本地完成安装、启动冒烟测试。
4. Only then manually **Publish** the draft in GitHub Releases. / 完成后才在 GitHub Releases 手动 **Publish** 草稿。

Read-only version checks / 只读版本检查：

```bash
npm run release:check
npm run release:check -- --tag vX.Y.Z
```

The default check does not modify files; `--tag` additionally checks the supplied release tag against the application version. `node scripts/release-version.mjs --prepare-lock` is reserved for the release PR bot to prepare lockfile changes, not a local release command. / 默认检查不修改文件；`--tag` 额外核对指定发版 tag 与应用版本。`node scripts/release-version.mjs --prepare-lock` 仅供发版 PR 机器人准备锁文件变更，不是本地发版命令。

Do not use `npm version` to publish, change versions during builds, hand-create release tags, or automatically push all tags. Version and lockfile changes belong in the reviewed release PR. / 不再使用 `npm version` 发版，禁止构建时改版本、手打发版 tag 或自动推送所有 tag；版本与锁文件变更必须进入经审阅的发版 PR。

Unsigned downloads may be blocked or warned about by Windows SmartScreen and macOS Gatekeeper; checksums establish file integrity, not publisher identity or notarization. Do not present unsigned artifacts as signed/notarized releases or ask users to disable OS security globally. The updater is outside this release work's scope. / 未签名下载可能被 Windows SmartScreen、macOS Gatekeeper 警告或拦截；校验和只能验证文件完整性，不能替代发布者签名或公证。不得将未签名产物宣传为已签名/已公证，也不要要求用户全局关闭系统安全保护。本轮不包含 updater。

## Security Rules / 安全约束

- Private keys and mnemonic phrases must not be written to localStorage, logs, URLs, version snapshots, or default CSV exports
- Sensitive values are masked by default; high-risk reveal actions require explicit user confirmation
- EVM transaction signing and broadcasting are centralized in the Rust Native Core
- Feature components should compose services/hooks/shared components instead of scattering provider, signer, or ABI logic

- 私钥与助记词不得写入 localStorage、日志、URL、版本快照或默认 CSV 导出
- 敏感信息默认脱敏，高风险显形需要用户确认
- EVM 交易签名与广播集中在 Rust Native Core
- 功能组件通过 services/hooks/shared 组合业务，避免散落 provider、signer、ABI 逻辑
