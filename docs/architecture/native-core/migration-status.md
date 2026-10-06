# Native Core migration status

更新时间：2026-10-06

状态：IN_PROGRESS。此前“生产迁移完成”结论已由审计撤回。

读取 Operation 引擎已存在；生产接线、完整写入生命周期、会话身份、Batch/Observation、Solana 和 Operation UI 尚未全部接齐。Rust signing helper 的存在不等于写入已具有持久化/恢复/幂等保证。

当前阶段、验收和提交证据以 docs/plan/implementation-map.md 为准。下列 2026-09-19 清单是历史迁移声明，不作为本轮验收通过证据。

M01 已验证完成：RPC/网络/ABI 接线修复、回执 pending 语义、契约 fixtures；前端 13 测试、Rust 72 测试、lint/build/fmt/clippy/Tauri check 通过。M02 正在实现，不能据 M01 推断写入生命周期完成。

生产目录结构见 [`production-repository-structure.md`](production-repository-structure.md)。

## 已迁移能力

- EVM chain identity、native balance、transaction count
- ABI contract reads and result decoding
- Native and ERC20 batch balance reads
- Basic chain data, multi-chain gas, transaction history and event log polling
- Native transfers, ERC20 transfers, ERC20 aggregation and ABI contract writes
- EIP-1559 transaction construction, secp256k1 signing and raw transaction broadcast

## 当前边界

- `src/native/client.js` 是前端唯一的 Tauri 调用边界。
- `src-tauri` 只负责 composition root、DTO/command adapter 和 Rust event forwarding。
- `crates/engine` 负责 domain validation、durable Operation、RPC adapter、ABI 编解码和 signing。
- `src/services/evm/abiService.js` 只保留 ABI 展示解析，不执行链上请求或签名。
- Solana provider 仍属于独立能力线，未被 EVM 迁移删除影响。

## 清理结果

- 已删除 `prototypes/foundation`。
- 已删除旧 EVM `providerFactory`、`signerFactory`、`contractService` 及对应过时测试。
- 已删除构建产物目录 `build/`、`dist/` 和 prototype 依赖/构建目录。

## 验证

- Rust engine tests: 18 passed.
- Rust signer test: passed.
- Tauri `cargo check --offline`: passed.
- `git diff --check`: passed.
- Frontend lint/build/test commands may exceed the current sandbox process timeout without output; rerun them in the normal development environment when needed.
