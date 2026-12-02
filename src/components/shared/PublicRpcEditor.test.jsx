import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import PublicRpcEditor from "./PublicRpcEditor.jsx";
import { ToolActivityProvider } from "../../state/ToolLifecycleContext.jsx";
import { getConnectionStatus } from "../../native/client.js";
import { inspectPublicRpc } from "../../native/publicRpc.js";

vi.mock("../../native/client.js", () => ({ getConnectionStatus: vi.fn() }));
vi.mock("../../native/publicRpc.js", () => ({ inspectPublicRpc: vi.fn() }));
vi.mock("../../config/chainRegistry.js", () => ({
  getEvmChainByKey: (key) => ({ chainId: key === "bsc" ? 56 : 1 }),
  getPublicRpcCandidates: () => [{ url: "https://public.example", tracking: "none" }],
  getPublicRpcCatalogInfo: () => ({ sourceUrl: "https://chainlist.org", fetchedAt: "2026-12-02T00:00:00Z", licenseUrl: "https://license.example/GPL-3.0", licensePath: "/licenses/chainlist-GPL-3.0.txt" }),
}));
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
beforeEach(() => vi.resetAllMocks());

it("drops an unvalidated URL draft when the tool becomes hidden", () => {
  const view = render(<ToolActivityProvider active><PublicRpcEditor value="https://rpc.invalid" /></ToolActivityProvider>);
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "https://rpc.invalid/?token=synthetic-draft" } });
  view.rerender(<ToolActivityProvider active={false}><PublicRpcEditor value="https://rpc.invalid" /></ToolActivityProvider>);
  expect(screen.queryByRole("textbox", { hidden: true })).toBeNull();
  view.rerender(<ToolActivityProvider active><PublicRpcEditor value="https://rpc.invalid" /></ToolActivityProvider>);
  expect(screen.getByRole("textbox")).toHaveValue("https://rpc.invalid");
});

it("does not apply a delayed validation after hiding the editor", async () => {
  let finish;
  getConnectionStatus.mockReturnValue(new Promise(resolve => { finish = resolve; }));
  const onSave = vi.fn();
  const view = render(<ToolActivityProvider active><PublicRpcEditor value="https://rpc.invalid" onSave={onSave} /></ToolActivityProvider>);
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  view.rerender(<ToolActivityProvider active={false}><PublicRpcEditor value="https://rpc.invalid" onSave={onSave} /></ToolActivityProvider>);
  await act(async () => finish({ profile: { endpoint: "https://rpc.invalid" } }));
  expect(onSave).not.toHaveBeenCalled();
});

it("only applies a selected public candidate after explicit native-validated save", async () => {
  const onSave = vi.fn();
  getConnectionStatus.mockResolvedValue({ profile: { endpoint: "https://public.example/" } });
  render(<PublicRpcEditor chainKey="eth" value="https://rpc.invalid" onSave={onSave} />);
  expect(screen.getByRole("link", { name: "ChainList" })).toHaveAttribute("href", "https://chainlist.org");
  expect(screen.getByRole("link", { name: "Upstream license (GPL-3.0)" })).toHaveAttribute("href", "https://license.example/GPL-3.0");
  expect(screen.getByRole("link", { name: "Local license copy" })).toHaveAttribute("href", "/licenses/chainlist-GPL-3.0.txt");
  expect(screen.getByText(/Snapshot fetched: 2026-12-02/)).toBeInTheDocument();
  expect(screen.getByText(/Catalog provided as-is/)).toBeInTheDocument();
  expect(getConnectionStatus).not.toHaveBeenCalled();
  expect(inspectPublicRpc).not.toHaveBeenCalled();
  fireEvent.mouseDown(screen.getByRole("combobox", { name: "Public RPC candidates" }));
  fireEvent.click(await screen.findByText("https://public.example · Tracking: none"));
  expect(screen.getByRole("textbox", { name: "RPC URL" })).toHaveValue("https://public.example");
  expect(onSave).not.toHaveBeenCalled();
  expect(getConnectionStatus).not.toHaveBeenCalled();
  expect(inspectPublicRpc).not.toHaveBeenCalled();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Use this RPC" })));
  expect(getConnectionStatus).toHaveBeenCalledWith({ family: "evm_rpc", endpoint: "https://public.example" });
  expect(onSave).toHaveBeenCalledWith("https://public.example/");
  expect(inspectPublicRpc).not.toHaveBeenCalled();
});

it("tests only the current draft once per click without saving or picking a node", async () => {
  let finish;
  inspectPublicRpc.mockReturnValue(new Promise(resolve => { finish = resolve; }));
  const onSave = vi.fn();
  render(<PublicRpcEditor chainKey="eth" value="https://rpc.invalid" onSave={onSave} />);
  fireEvent.change(screen.getByRole("textbox", { name: "RPC URL" }), { target: { value: "https://draft.example" } });
  expect(inspectPublicRpc).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Test this RPC" }));
  expect(screen.getByRole("button", { name: "Testing…" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Testing…" }));
  expect(inspectPublicRpc).toHaveBeenCalledTimes(1);
  expect(inspectPublicRpc).toHaveBeenCalledWith({ endpoint: "https://draft.example", chainId: 1 }, { signal: expect.any(AbortSignal) });
  await act(async () => finish({ elapsedMs: 42, blockNumber: "0x123" }));
  expect(screen.getByRole("status")).toHaveTextContent("Total request time: 42 ms");
  expect(screen.getByRole("status")).toHaveTextContent("Block number: 0x123");
  expect(screen.getByText(/not a pure ping or a guarantee of debug support/)).toBeInTheDocument();
  expect(onSave).not.toHaveBeenCalled();
  expect(getConnectionStatus).not.toHaveBeenCalled();
  expect(inspectPublicRpc).toHaveBeenCalledTimes(1);
});

it("invalidates a pending measurement when the draft changes", async () => {
  let finish;
  inspectPublicRpc.mockReturnValue(new Promise(resolve => { finish = resolve; }));
  render(<PublicRpcEditor chainKey="eth" value="https://rpc.invalid" />);
  fireEvent.click(screen.getByRole("button", { name: "Test this RPC" }));
  const signal = inspectPublicRpc.mock.calls[0][1].signal;
  fireEvent.change(screen.getByRole("textbox", { name: "RPC URL" }), { target: { value: "https://new.example" } });
  expect(signal.aborted).toBe(true);
  await act(async () => finish({ elapsedMs: 42, blockNumber: "0x123" }));
  expect(screen.queryByRole("status")).toBeNull();
  expect(screen.getByRole("textbox", { name: "RPC URL" })).toHaveValue("https://new.example");
});

it.each(["hide", "unmount", "chain", "endpoint"])("discards late measurements after %s", async (change) => {
  let finish;
  inspectPublicRpc.mockReturnValue(new Promise(resolve => { finish = resolve; }));
  const editor = (active = true, chainKey = "eth", value = "https://rpc.invalid") => <ToolActivityProvider active={active}><PublicRpcEditor chainKey={chainKey} value={value} /></ToolActivityProvider>;
  const view = render(editor());
  fireEvent.click(screen.getByRole("button", { name: "Test this RPC" }));
  const signal = inspectPublicRpc.mock.calls[0][1].signal;
  if (change === "unmount") view.unmount();
  else if (change === "hide") view.rerender(editor(false));
  else if (change === "chain") view.rerender(editor(true, "bsc"));
  else view.rerender(editor(true, "eth", "https://new.example"));
  expect(signal.aborted).toBe(true);
  await act(async () => finish({ elapsedMs: 42, blockNumber: "0x123" }));
  expect(screen.queryByRole("status")).toBeNull();
});

it("shows a failed measurement and clears it when editing", async () => {
  inspectPublicRpc.mockRejectedValue(new Error("Wrong network: expected 1"));
  render(<PublicRpcEditor chainKey="eth" value="https://rpc.invalid" />);
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Test this RPC" })));
  expect(screen.getByText("Wrong network: expected 1")).toBeInTheDocument();
  expect(screen.queryByRole("status")).toBeNull();
  fireEvent.change(screen.getByRole("textbox", { name: "RPC URL" }), { target: { value: "https://new.example" } });
  expect(screen.queryByText("Wrong network: expected 1")).toBeNull();
});

it("blocks embedded credentials before testing and preserves the template save path", async () => {
  const onSave = vi.fn();
  getConnectionStatus.mockResolvedValue({ profile: { endpoint: "https://rpc.example/{credential}" } });
  render(<PublicRpcEditor chainKey="eth" value="https://rpc.invalid" onSave={onSave} />);
  fireEvent.change(screen.getByRole("textbox", { name: "RPC URL" }), { target: { value: "https://rpc.example/?token=synthetic-draft" } });
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Test this RPC" })));
  expect(inspectPublicRpc).not.toHaveBeenCalled();
  expect(screen.getByRole("textbox", { name: "RPC URL" })).toHaveValue("");
  expect(screen.getByText(/Use a public RPC template with/)).toBeInTheDocument();
  fireEvent.change(screen.getByRole("textbox", { name: "RPC URL" }), { target: { value: "https://rpc.example/{credential}" } });
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save" })));
  expect(onSave).toHaveBeenCalledWith("https://rpc.example/{credential}");
});

it("retains manual Solana editing without EVM candidates or probes", async () => {
  const onSave = vi.fn();
  getConnectionStatus.mockResolvedValue({ profile: { endpoint: "https://solana.example" } });
  render(<PublicRpcEditor chainKey="mainnet" family="solana_rpc" value="https://solana.example" onSave={onSave} />);
  expect(screen.queryByRole("combobox")).toBeNull();
  expect(screen.queryByRole("button", { name: "Test this RPC" })).toBeNull();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save" })));
  expect(getConnectionStatus).toHaveBeenCalledWith({ family: "solana_rpc", endpoint: "https://solana.example" });
  expect(onSave).toHaveBeenCalledWith("https://solana.example");
  expect(inspectPublicRpc).not.toHaveBeenCalled();
});

it("tests an imported connection against its recorded ID rather than a registry fallback", async () => {
  inspectPublicRpc.mockResolvedValue({ elapsedMs: 12, blockNumber: "42" });
  render(<PublicRpcEditor chainKey="transaction-chain-123" chainId="123" value="https://imported.example" />);
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Test this RPC" })));
  expect(inspectPublicRpc).toHaveBeenCalledWith({ endpoint: "https://imported.example", chainId: 123 }, { signal: expect.any(AbortSignal) });
  expect(screen.getByRole("status")).toHaveTextContent("Block number: 42");
});
