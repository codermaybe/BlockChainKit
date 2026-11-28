# BlockchainKit

BlockchainKit is a desktop interaction toolkit for EVM and Solana workflows. It uses React + Vite for the frontend and Tauri v2 for the desktop shell.

BlockchainKit 是一个面向 EVM 与 Solana 工作流的桌面交互工具箱。前端使用 React + Vite，桌面端使用 Tauri v2。

Repository / 代码仓库：https://github.com/codermaybe/BlockChainKit

## Features / 功能

- EVM balance and data queries: native balance, contract reads, Explorer API, unit conversion
- EVM transactions: session signing identities, reviewed transfers, chain data
- EVM advanced tools: transaction history, contract event listener
- Generic contract interaction from ABI presets or imported ABI
- Local ABI codec: Cast-style signatures, custom parameter rows, calldata/parameters/return values, bidirectional editing
- Batch workflows: frozen balance checks, token transfer, selected-chain network/Gas queries
- Solana tools: genesis-verified SOL/SPL/Token-2022 balance batches
- Shared capabilities: RPC settings, Explorer API key, durable task center, masked sensitive inputs

- EVM 余额与基础查询：原生余额、合约查询、Explorer API、单位换算
- EVM 交易：会话签名身份、固定计划转账、基础链数据
- EVM 进阶工具：交易历史、合约事件监听
- 通用合约交互：基于 ABI 预设或导入 ABI 生成读写面板
- 本地 ABI 编解码：Cast 风格签名、自定义参数行、调用数据/纯参数/返回值、双向编辑转换
- 批量任务：固定批量余额检查、批量转账、所选链网络/Gas 查询
- Solana 工具：genesis 核验后的 SOL/SPL/Token-2022 余额批次
- 全局能力：RPC 配置、Explorer API Key、持久化任务中心、敏感输入脱敏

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

Run the same checks used by CI / 运行与 CI 顺序一致的检查：

```bash
npm run verify:ci
```

`verify:ci` runs `npm ci --ignore-scripts`, lint, tests, and the Vite build. It is useful before pushing because it catches lockfile mismatches and static check failures.

`verify:ci` 会执行 `npm ci --ignore-scripts`、lint、test 和 Vite build。推送前运行可以提前发现 lockfile 失配与静态检查问题。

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

- `.github/workflows/ci.yml`: lint, tests, and Vite build for pull requests and `main`/`master` pushes
- `.github/workflows/tauri-nightly.yml`: nightly desktop artifacts from `main`
- `.github/workflows/tauri-release.yml`: official Tauri release from `v*` tags

- `.github/workflows/ci.yml`：PR 与 `main`/`master` push 的 lint、test、Vite build
- `.github/workflows/tauri-nightly.yml`：`main` 分支夜间桌面产物
- `.github/workflows/tauri-release.yml`：`v*` tag 触发正式 Tauri Release

The project uses Husky for a `pre-push` hook. After `npm install`, `git push` runs `npm run verify:ci` first.

项目使用 Husky 配置 `pre-push` hook。执行过 `npm install` 后，`git push` 会先运行 `npm run verify:ci`。

## Versioning and Releases / 版本与发版

The canonical version is `package.json`. Running `npm version` triggers `scripts/sync-version.js`, which synchronizes:

- `src-tauri/tauri.conf.json`
- `src-tauri/Cargo.toml`
- `src-tauri/Cargo.lock`
- `src-tauri/src/main.rs`

版本号以 `package.json` 为准。执行 `npm version` 会触发 `scripts/sync-version.js`，同步以下文件：

- `src-tauri/tauri.conf.json`
- `src-tauri/Cargo.toml`
- `src-tauri/Cargo.lock`
- `src-tauri/src/main.rs`

Patch release / 发补丁版本：

```bash
npm version patch
```

Minor release / 发次版本：

```bash
npm version minor
```

`npm version` updates `package.json` and `package-lock.json`, synchronizes Tauri/Rust metadata, creates the version commit and `v*` tag, then `postversion` pushes commits and tags. Pushing the tag triggers the BlockchainKit Release workflow.

`npm version` 会更新 `package.json` 与 `package-lock.json`，同步 Tauri/Rust 元数据，创建版本 commit 和 `v*` tag，然后由 `postversion` 推送 commit 与 tag。推送 tag 后会触发 BlockchainKit Release workflow。

## Security Rules / 安全约束

- Private keys and mnemonic phrases must not be written to localStorage, logs, URLs, version snapshots, or default CSV exports
- Sensitive values are masked by default; high-risk reveal actions require explicit user confirmation
- EVM transaction signing and broadcasting are centralized in the Rust Native Core
- Feature components should compose services/hooks/shared components instead of scattering provider, signer, or ABI logic

- 私钥与助记词不得写入 localStorage、日志、URL、版本快照或默认 CSV 导出
- 敏感信息默认脱敏，高风险显形需要用户确认
- EVM 交易签名与广播集中在 Rust Native Core
- 功能组件通过 services/hooks/shared 组合业务，避免散落 provider、signer、ABI 逻辑
