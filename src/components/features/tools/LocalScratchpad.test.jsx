import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import LocalScratchpad from "./LocalScratchpad.jsx";
import { runScratchpad } from "../../../native/scratchpad.js";
vi.mock("../../../native/scratchpad.js", () => ({ runScratchpad: vi.fn() }));
vi.mock("../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
beforeEach(() => vi.resetAllMocks());

it("passes raw input to Native and displays exact returned values without JS arithmetic", async () => {
  runScratchpad.mockResolvedValue({ fields: [{ name: "decimal", value: "115792089237316195423570985008687907853269984665640564039457584007913129639935" }] });
  render(<LocalScratchpad kind="convert" />);
  fireEvent.change(screen.getByLabelText("输入"), { target: { value: "0x" + "ff".repeat(32) } });
  fireEvent.click(screen.getByRole("button", { name: /计\s*算/ }));
  expect(await screen.findByDisplayValue("115792089237316195423570985008687907853269984665640564039457584007913129639935")).toBeVisible();
  expect(runScratchpad).toHaveBeenCalledWith({ kind: "convert", encoding: "hex", input: "0x" + "ff".repeat(32) });
});

it("discards an old response after editing or hiding the tool", async () => {
  let resolve; runScratchpad.mockImplementation(() => new Promise(done => { resolve = done; }));
  const view = render(<LocalScratchpad />);
  fireEvent.click(screen.getByRole("button", { name: /计\s*算/ }));
  fireEvent.change(screen.getByLabelText("输入"), { target: { value: "new" } });
  await act(async () => resolve({ fields: [{ name: "selector", value: "stale" }] }));
  expect(screen.queryByDisplayValue("stale")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /计\s*算/ }));
  view.rerender(<LocalScratchpad active={false} />);
  await act(async () => resolve({ fields: [{ name: "selector", value: "hidden" }] }));
  expect(screen.queryByDisplayValue("hidden")).toBeNull();
});
