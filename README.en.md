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

Some queries, simulations, and tracing features depend on RPC node capabilities. Before broadcasting, verify the network, addresses, amounts, authorizations, and fees. Simulation results do not guarantee transaction success.

Windows installers are unsigned by default; macOS uses ad-hoc signing without Apple notarization, so OS security warnings may remain. Checksums verify integrity, not publisher identity.
