![BlockchainKit desktop toolkit demo](demo.png)

# BlockchainKit

[简体中文](README.md) · English

A desktop blockchain interaction toolkit for EVM and Solana.

[Download](https://github.com/codermaybe/BlockChainKit/releases) · [Report an issue](https://github.com/codermaybe/BlockChainKit/issues)

## Features

- Balance lookup: Query EVM native and token balances, plus Solana SOL, SPL, and Token-2022 balances.
- Networks and public RPCs: Search by network name or Chain ID, choose endpoints from the [ChainList](https://chainlist.org) public directory, and explicitly test one selected RPC for availability and request time. Currently supports EVM networks with 18-decimal native currencies.
- Contract interaction: Load interfaces from an ABI directory, file, text, or preset; find and call methods by function signature or selector.
- Transaction analysis: Decode transaction input, receipt events, and revert data; inspect call traces supported by the node.
- Storage inspection: Read variables, mappings, and arrays using compiler storage layouts.
- Execution simulation: Inspect execution results, accounts, and storage changes through node-supported simulation and tracing APIs.
- Transfers: Prepare single or batch EVM native and ERC20 transfers; review plans before signing and broadcasting.
- On-chain data: Query accounts, networks, gas, and transaction history; observe contract events.
- RPC console: Explicitly send RPC requests to the selected node and inspect responses.
- Encoding and decoding: Work with ABI parameters, calldata, return values, RLP, and common data formats.
- Local calculations: Precise unit conversion, custom token decimals, integer arithmetic, and signature decomposition.
- Message signing: Review and perform EIP-191 and EIP-712 message signing and signer recovery.
- Task center: Inspect persisted operation records, per-item results, and execution traces; cancel tasks or reconcile transaction receipts.

Some debugging features depend on RPC node capabilities. Before broadcasting, verify the network, addresses, amounts, authorizations, and fees. Simulation results do not guarantee transaction success.

## Development and testing

See the [testing guide](TESTING.md) for test ownership, commands, and authoring conventions.

## Releasing (repository owner)

1. Use the Node/npm versions specified in `package.json`. Before releasing, synchronize the versions in `package.json`, both the top-level and root-package entries in `package-lock.json`, and `src-tauri/Cargo.toml`; the `tauri.conf.json` version reference can remain `../package.json`. Run `node scripts/release-version.mjs --prepare-lock` to update only the local application's Cargo.lock version, then `npm run release:check`.
2. Commit and push to `main` yourself. In Actions, open **BlockchainKit Release**, select `main`, enter the matching `vX.Y.Z` (currently `v0.5.0`), enable `confirm`, and run it. Only the repository owner may start or rerun a release. No manually pre-created tag is needed.
3. The workflow verifies a fixed commit, builds four platforms, then automatically publishes five installers, `SHA256SUMS`, and `SOURCE.json`. A failed attempt's matching source tag/draft can be retried; rerun all jobs if artifacts have expired. Published releases and prereleases cannot be overwritten: bump the version instead. If multiple releases share the tag, the workflow refuses to choose one; resolve the ambiguity on GitHub before retrying.

The repository must allow Actions to create tags and releases with `contents: write`, and tag rules must permit the workflow to create the target tag. Windows installers are unsigned by default; macOS uses ad-hoc signing without Apple notarization, so OS security warnings may remain. For trusted macOS signing, configure `APPLE_CERTIFICATE` (base64 `.p12`) and `APPLE_CERTIFICATE_PASSWORD` (an empty password is supported); omit `APPLE_SIGNING_IDENTITY` to detect it from the certificate. Notarization requires all of `APPLE_ID`, an app-specific `APPLE_PASSWORD`, and `APPLE_TEAM_ID`. Checksums verify integrity, not publisher identity.
