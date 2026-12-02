import { expect, it } from "vitest";
import { transactionDebugHandoff } from "./transactionDebugHandoff.js";

const payload = { kind: "transaction-debug", hash: `0x${"ab".repeat(32)}`, address: `0x${"12".repeat(20)}`, endpoint: "https://rpc.example/__bk_session_credential__", expectedNetwork: "0x38" };

it("preserves the recorded network and restores its public credential template", () => {
  expect(transactionDebugHandoff(payload)).toEqual({ hash: payload.hash, address: payload.address, connection: { chainKey: "bsc-mainnet", chainId: "56", rpc: "https://rpc.example/{credential}", symbol: "BNB", name: "BNB Smart Chain Mainnet" } });
});

it("keeps unknown chain IDs exact without assigning a known chain or changing the endpoint", () => {
  expect(transactionDebugHandoff({ ...payload, expectedNetwork: "9007199254740993", endpoint: "http://127.0.0.1:9545/custom" }).connection).toMatchObject({ chainKey: "transaction-chain-9007199254740993", chainId: "9007199254740993", symbol: "native", rpc: "http://127.0.0.1:9545/custom" });
});

it.each([
  { address: "" }, { address: "0x1234" }, { hash: "0x1234" }, { expectedNetwork: null },
  { expectedNetwork: 9007199254740992 }, { expectedNetwork: "18446744073709551616" },
  { expectedNetwork: "1.5" }, { endpoint: "file:///tmp/rpc" }, { endpoint: undefined },
])("rejects incomplete or imprecise handoffs (%j)", changes => {
  expect(transactionDebugHandoff({ ...payload, ...changes })).toBeNull();
});
