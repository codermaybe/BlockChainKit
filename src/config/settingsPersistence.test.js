// @vitest-environment node
import { expect, it } from "vitest";
import { nonSecretSettings } from "./settingsPersistence.js";

it("never restores or persists API keys and embedded RPC authentication", () => {
  const result = nonSecretSettings({ preferredEvmChainKey: "eth-sepolia", etherscanApiKey: "session-only", arbitrarySecret: "must-not-copy", rpcOverrides: { evm: { public: "https://rpc.test", token: "https://rpc.test?apikey=session-only", path: "https://rpc.test/v3/session-only", basic: "https://user:session-only@rpc.test", template: "https://rpc.test/{credential}" }, solana: {} } });
  expect(result.rpcOverrides.evm).toEqual({ public: "https://rpc.test", template: "https://rpc.test/{credential}" });
  expect(JSON.stringify(result)).not.toContain("session-only");
  expect(result).not.toHaveProperty("etherscanApiKey");
  expect(result).not.toHaveProperty("arbitrarySecret");
  expect(nonSecretSettings(null).rpcOverrides).toEqual({ evm: {}, solana: {} });
});
