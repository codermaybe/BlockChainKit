import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import GlobalSettingsDrawer from "./GlobalSettingsDrawer.jsx";
import ChainRpcSelector from "./ChainRpcSelector.jsx";

const state = vi.hoisted(() => ({
  evmOptions: Array.from({ length: 2048 }, (_, index) => ({ value: `chain-${index}`, label: `Network ${index} (${index + 1})` })),
  solanaOptions: [{ value: "mainnet", label: "Solana Mainnet" }],
  getEvmRpcOverride: vi.fn(),
  getResolvedEvmRpc: vi.fn(),
  setEvmRpcOverride: vi.fn(),
  getSolanaRpcOverride: vi.fn(),
  getResolvedSolanaRpc: vi.fn(),
  setSolanaRpcOverride: vi.fn(),
}));
vi.mock("../../config/chainRegistry", () => ({
  getEvmChainOptions: () => state.evmOptions,
  getSolanaClusterOptions: () => state.solanaOptions,
}));
vi.mock("../../state/AppSettingsContext", () => ({
  useAppSettings: () => ({ ...state, preferredEvmChainKey: "chain-0", preferredSolanaClusterKey: "mainnet" }),
}));
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en", t: key => key }) }));
vi.mock("./ConnectionCredentialControl.jsx", () => ({ default: () => null }));
vi.mock("./PublicRpcEditor.jsx", () => ({
  default: ({ chainKey, family, onSave }) => <div role="region" aria-label="RPC editor">
    {family}:{chainKey}
    <button onClick={() => onSave("https://chosen.example")}>Apply draft</button>
  </div>,
}));

beforeEach(() => {
  vi.resetAllMocks();
  state.getEvmRpcOverride.mockReturnValue("");
  state.getResolvedEvmRpc.mockImplementation(key => `https://${key}.example`);
  state.getSolanaRpcOverride.mockReturnValue("");
  state.getResolvedSolanaRpc.mockReturnValue("https://solana.example");
});

it("resolves only one selected EVM network and retains one Solana editor", async () => {
  const view = render(<GlobalSettingsDrawer open onClose={vi.fn()} />);
  expect(new Set(state.getResolvedEvmRpc.mock.calls.map(([key]) => key))).toEqual(new Set(["chain-0"]));
  expect(state.getResolvedEvmRpc.mock.calls.length).toBeLessThan(10);
  expect(screen.getAllByRole("button", { name: "chainRpc.edit" })).toHaveLength(2);
  expect(screen.queryByRole("region", { name: "RPC editor" })).toBeNull();
  expect(screen.getByText(/18-decimal native currencies/)).toBeInTheDocument();

  const network = screen.getByRole("combobox", { name: "settings.evmRpc" });
  fireEvent.mouseDown(network);
  fireEvent.change(network, { target: { value: "2048" } });
  fireEvent.click(await screen.findByText("Network 2047 (2048)"));
  fireEvent.click(screen.getAllByRole("button", { name: "chainRpc.edit" })[0]);
  expect(screen.getByRole("region", { name: "RPC editor" })).toHaveTextContent("evm_rpc:chain-2047");
  fireEvent.click(screen.getByRole("button", { name: "Apply draft" }));
  expect(state.setEvmRpcOverride).toHaveBeenCalledWith("chain-2047", "https://chosen.example");
  expect(screen.queryByRole("region", { name: "RPC editor" })).toBeNull();

  fireEvent.click(screen.getAllByRole("button", { name: "chainRpc.edit" })[1]);
  expect(screen.getByRole("region", { name: "RPC editor" })).toHaveTextContent("solana_rpc:mainnet");
  view.rerender(<GlobalSettingsDrawer open={false} onClose={vi.fn()} />);
  expect(screen.queryByRole("region", { name: "RPC editor", hidden: true })).toBeNull();
});

it("searches chain names and IDs while keeping the RPC editor explicitly opened", async () => {
  const onChangeChain = vi.fn();
  render(<ChainRpcSelector chainKey="chain-0" rpc="https://rpc.example" chainOptions={state.evmOptions} onChangeChain={onChangeChain} onChangeRpc={vi.fn()} />);
  expect(screen.queryByRole("region", { name: "RPC editor" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "chainRpc.edit" }));
  expect(screen.getByRole("region", { name: "RPC editor" })).toHaveTextContent("evm_rpc:chain-0");
  const network = screen.getByRole("combobox", { name: "chainRpc.chain" });
  fireEvent.mouseDown(network);
  fireEvent.change(network, { target: { value: "Network 2047" } });
  fireEvent.click(await screen.findByText("Network 2047 (2048)"));
  expect(onChangeChain).toHaveBeenCalledWith("chain-2047");
  expect(screen.queryByRole("region", { name: "RPC editor" })).toBeNull();
});
