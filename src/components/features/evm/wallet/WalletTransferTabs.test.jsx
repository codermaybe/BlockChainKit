import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import WalletTransfer from "./WalletTransfer.jsx";
import { ToolNavigationContext } from "../../../../state/ToolNavigationContext.jsx";
import { importSessionIdentity, prepareEvmWrite } from "../../../../native/client.js";

vi.mock("../../../../hooks/useChainRpc.js", () => ({ useChainRpc: () => ({ chainKey: "eth", chainId: 1, rpc: "https://rpc.example", symbol: "ETH" }) }));
vi.mock("../../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../../../native/client.js", () => ({ importSessionIdentity: vi.fn(), prepareEvmWrite: vi.fn(), revokeSessionIdentity: vi.fn() }));
vi.mock("../../../shared/ChainRpcSelector.jsx", () => ({ default: () => null }));
vi.mock("../../../shared/WriteOperationPanel.jsx", () => ({ default: () => null }));
vi.mock("../../../shared/SensitiveField.jsx", () => ({ default: ({ value, setValue }) => <input aria-label="Signing draft" value={value} onChange={event => setValue(event.target.value)} /> }));
vi.mock("./StuckTransactionPanel.jsx", async () => {
  const { useToolActive } = await import("../../../../state/ToolLifecycleContext.jsx");
  return { default: function Rescue({ draft }) {
    return <><output data-testid="rescue-draft">{JSON.stringify(draft)}</output><output data-testid="rescue-active">{String(useToolActive())}</output></>;
  } };
});

const payload = { kind: "transaction-rescue", hash: `0x${"ab".repeat(32)}`, endpoint: "https://bsc.example/__bk_session_credential__", expectedNetwork: "0x38", action: "cancel" };
const tree = (request = null, active = true) => <ToolNavigationContext.Provider value={{ request, navigate: vi.fn() }}><WalletTransfer active={active} /></ToolNavigationContext.Provider>;
beforeEach(() => vi.clearAllMocks());

it("opens each handoff only once and keeps its source connection without executing or importing an identity", async () => {
  const request = { id: "transfer", token: "first", payload };
  const view = render(tree(request));
  await screen.findByTestId("rescue-draft");
  expect(JSON.parse(screen.getByTestId("rescue-draft").textContent)).toEqual({ token: "first", hash: payload.hash, action: "cancel", endpoint: "https://bsc.example/{credential}", expectedNetwork: "56" });
  expect(screen.getByRole("tab", { name: "卡单处理" })).toHaveAttribute("aria-selected", "true");
  fireEvent.click(screen.getByRole("tab", { name: "转账", exact: true }));
  view.rerender(tree({ ...request }));
  expect(screen.getByRole("tab", { name: "转账", exact: true })).toHaveAttribute("aria-selected", "true");
  view.rerender(tree({ ...request, token: "second" }));
  await waitFor(() => expect(screen.getByRole("tab", { name: "卡单处理" })).toHaveAttribute("aria-selected", "true"));
  expect(JSON.parse(screen.getByTestId("rescue-draft").textContent).token).toBe("second");
  expect(importSessionIdentity).not.toHaveBeenCalled();
  expect(prepareEvmWrite).not.toHaveBeenCalled();
});

it("retains transfer fields across tabs, clears the secret and combines parent/tab visibility", async () => {
  const view = render(tree());
  fireEvent.change(screen.getByLabelText("目标地址"), { target: { value: "recipient draft" } });
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  fireEvent.click(screen.getByRole("tab", { name: "卡单处理" }));
  await screen.findByTestId("rescue-active");
  expect(screen.getByLabelText("Signing draft")).toHaveValue("");
  expect(screen.getByTestId("rescue-active")).toHaveTextContent("true");
  view.rerender(tree(null, false));
  expect(screen.getByTestId("rescue-active")).toHaveTextContent("false");
  view.rerender(tree());
  fireEvent.click(screen.getByRole("tab", { name: "转账", exact: true }));
  expect(screen.getByLabelText("目标地址")).toHaveValue("recipient draft");
  expect(screen.getByTestId("rescue-active")).toHaveTextContent("false");
});

it("defers a hidden handoff until visible and ignores malformed or unrelated requests", async () => {
  const request = { id: "transfer", token: "hidden", payload };
  const view = render(tree(request, false));
  expect(screen.queryByTestId("rescue-draft")).toBeNull();
  view.rerender(tree({ ...request, payload: { ...payload, expectedNetwork: 9007199254740992 } }));
  expect(screen.getByRole("tab", { name: "转账", exact: true })).toHaveAttribute("aria-selected", "true");
  view.rerender(tree({ ...request, id: "contract" }));
  expect(screen.queryByTestId("rescue-draft")).toBeNull();
  view.rerender(tree(request));
  await screen.findByTestId("rescue-draft");
  expect(JSON.parse(screen.getByTestId("rescue-draft").textContent).token).toBe("hidden");
});
