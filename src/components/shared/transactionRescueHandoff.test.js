import { expect, it } from "vitest";
import { transactionRescueHandoff } from "./transactionRescueHandoff.js";

const payload = { kind: "transaction-rescue", hash: `0x${"ab".repeat(32)}`, endpoint: "https://rpc.example/__bk_session_credential__", expectedNetwork: "0x38", action: "cancel" };

it("keeps the source connection, hash and action without carrying signing authority", () => {
  expect(transactionRescueHandoff({ ...payload, identityRef: "unused", confirmed: true })).toEqual({
    hash: payload.hash, address: undefined, action: "cancel",
    connection: { chainKey: "bsc-mainnet", chainId: "56", rpc: "https://rpc.example/{credential}", symbol: "BNB", name: "BNB Smart Chain Mainnet" },
  });
});

it("accepts an address pool draft without requiring a transaction hash", () => {
  const address = `0x${"12".repeat(20)}`;
  expect(transactionRescueHandoff({ ...payload, hash: undefined, address, action: undefined })).toMatchObject({ address, action: "speed_up" });
});

it.each([
  { hash: undefined }, { hash: "0x1234" }, { address: "invalid" }, { action: "broadcast" },
  { expectedNetwork: 9007199254740992 }, { expectedNetwork: "18446744073709551616" },
  { expectedNetwork: null }, { endpoint: "file:///tmp/rpc" }, { kind: "transaction-debug" },
])("rejects an unusable navigation draft (%j)", changes => {
  expect(transactionRescueHandoff({ ...payload, ...changes })).toBeNull();
});
