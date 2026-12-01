import { useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import CodecTools from "./CodecTools.jsx";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { ToolNavigationContext } from "../../../state/ToolNavigationContext.jsx";
vi.mock("../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("./LocalScratchpad.jsx", () => ({ default: function Scratch({ kind }) {
  const [value, setValue] = useState("");
  const active = useToolActive();
  return <input aria-label={kind} value={value} data-active={String(active)} onChange={event => setValue(event.target.value)} />;
} }));
vi.mock("../evm/tools/AbiCodec.jsx", () => ({ default: () => <div>ABI editor</div> }));
vi.mock("../evm/tools/UnitConverter.jsx", () => ({ default: () => <div>Unit editor</div> }));
vi.mock("./Base64Tools.jsx", () => ({ default: () => <div>Base64 editor</div> }));
vi.mock("./RawTransactionPanel.jsx", () => ({ default: () => <div>Transaction editor</div> }));
vi.mock("./DeploymentAddressPanel.jsx", () => ({ default: () => <div>Deployment editor</div> }));

it("keeps five top-level groups with ABI first and honors unit handoffs", async () => {
  const tree = request => <ToolNavigationContext.Provider value={{ request }}><CodecTools /></ToolNavigationContext.Provider>;
  const view = render(tree(null));
  await screen.findByText("ABI editor");
  expect(screen.getAllByRole("tab")).toHaveLength(5);
  expect(screen.getAllByRole("tab")[0]).toHaveTextContent("ABI 编解码");
  view.rerender(tree({ id: "codecs", payload: { codecTab: "units" } }));
  await waitFor(() => expect(screen.getByText("Unit editor")).toBeVisible());
});

it("retains public local drafts when old deep links switch calculation tools", async () => {
  const tree = (tool, active = true) => <ToolNavigationContext.Provider value={{ request: { id: "codecs", payload: { codecTab: tool } } }}><CodecTools active={active} initialTab="hash" /></ToolNavigationContext.Provider>;
  const view = render(tree("hash"));
  fireEvent.change(await screen.findByLabelText("hash"), { target: { value: "keep this draft" } });
  view.rerender(tree("timestamp"));
  await waitFor(() => expect(screen.getByLabelText("timestamp")).toBeVisible());
  expect(screen.getByLabelText("hash")).toHaveAttribute("data-active", "false");
  view.rerender(tree("hash"));
  await waitFor(() => expect(screen.getByLabelText("hash")).toBeVisible());
  expect(screen.getByLabelText("hash")).toHaveValue("keep this draft");
  view.rerender(tree("hash", false));
  expect(screen.getByLabelText("hash")).toHaveAttribute("data-active", "false");
});
