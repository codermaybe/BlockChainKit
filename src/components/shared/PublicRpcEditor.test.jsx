import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import PublicRpcEditor from "./PublicRpcEditor.jsx";
import { ToolActivityProvider } from "../../state/ToolLifecycleContext.jsx";
import { getConnectionStatus } from "../../native/client.js";

vi.mock("../../native/client.js", () => ({ getConnectionStatus: vi.fn() }));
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
