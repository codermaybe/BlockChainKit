![BlockchainKit 桌面工具箱演示](demo.png)

# BlockchainKit

简体中文 · [English](README.en.md)

面向 EVM 与 Solana 的桌面区块链交互工具箱。

[下载工具箱](https://github.com/codermaybe/BlockChainKit/releases) · [问题反馈](https://github.com/codermaybe/BlockChainKit/issues)

## 功能

- 余额查询：查询 EVM 原生币、代币余额，以及 Solana SOL、SPL 和 Token-2022 余额。
- 网络与公共 RPC：按链名或 Chain ID 搜索网络，从 [ChainList](https://chainlist.org) 公共目录选择节点，按需单独测试所选 RPC 的可用性与请求耗时；当前支持 18 位原生币的 EVM 网络。
- 合约交互：从 ABI 目录、文件、文本或预设加载合约接口，按函数签名和 selector 查找并调用方法。
- 交易分析：解码交易输入、回执事件和回滚数据，查看节点支持的调用追踪。
- 存储查询：结合编译器存储布局读取变量、Mapping 和数组内容。
- 执行模拟：通过节点支持的模拟与追踪接口查看执行结果、账户及存储变化。
- 转账操作：准备单笔或批量 EVM 原生币、ERC20 转账，审核计划后签名并发送。
- 链上数据：查询账户、网络、Gas、交易历史，观察合约事件。
- RPC 控制台：向所选节点显式发送 RPC 请求并查看响应。
- 编解码工具：处理 ABI 参数、Calldata、返回值、RLP 和常用数据格式。
- 本地计算：精确单位换算、自定义代币精度、整数运算与签名分解。
- 消息签名：审核并执行 EIP-191、EIP-712 消息签名与地址恢复。
- 任务中心：查看持久化操作记录、逐项结果、执行 Trace，取消任务或核对交易回执。

部分查询、模拟与追踪功能依赖 RPC 节点支持。发送交易前请核对网络、地址、金额、授权及费用；模拟结果不保证实际交易成功。

默认 Windows 安装包未做代码签名；macOS 使用 ad-hoc 签名，未经 Apple 公证，仍可能触发系统安全提示。校验和只用于完整性核对，不等于发布者身份认证。
