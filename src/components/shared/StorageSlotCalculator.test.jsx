import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import StorageSlotCalculator from "./StorageSlotCalculator.jsx";
import { calculateStorageSlot } from "../../native/scratchpad.js";
vi.mock("../../native/scratchpad.js", () => ({ calculateStorageSlot: vi.fn() }));
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>, Button: ({ children, loading, disabled, ...props }) => <button disabled={loading || disabled} {...props}>{children}</button>,
  Input: props => <input {...props} />, Select: ({ options, onChange, ...props }) => <select {...props} onChange={event => onChange(event.target.value)}>{options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}</select>,
}));
const reply = { slot: "9007199254740993", slot_hex: "0x" + "ab".repeat(32), byte_offset: "27", bit_offset: "216", bit_width: "24", formula: "packed", steps: [] };
beforeEach(() => { vi.resetAllMocks(); calculateStorageSlot.mockResolvedValue(reply); });

it("separates local calculation, filling and querying, with explicit packed offsets", async () => {
  const apply = vi.fn(); render(<StorageSlotCalculator canQuery onApply={apply} />);
  fireEvent.click(screen.getByText("Storage 槽位计算器"));
  fireEvent.change(screen.getByLabelText("Storage layout"), { target: { value: "dynamic_array" } });
  fireEvent.change(screen.getByLabelText("Array index"), { target: { value: "9007199254740993" } });
  fireEvent.change(screen.getByLabelText("Element bits"), { target: { value: "24" } });
  fireEvent.click(screen.getByRole("button", { name: "计算槽位" }));
  await screen.findByText("27 / 216");
  expect(calculateStorageSlot).toHaveBeenCalledWith({ kind: "dynamic_array", slot: "0", index: "9007199254740993", layout: { kind: "packed", bits: "24" } }, expect.anything());
  expect(apply).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "填入槽位" })); expect(apply).toHaveBeenLastCalledWith(reply.slot_hex, false);
  fireEvent.click(screen.getByRole("button", { name: "填入并查询" })); expect(apply).toHaveBeenLastCalledWith(reply.slot_hex, true);
});

it("invalidates calculated slots and late replies when the account context changes", async () => {
  let resolve; calculateStorageSlot.mockReturnValue(new Promise(done => { resolve = done; }));
  const apply = vi.fn(), view = render(<StorageSlotCalculator contextKey="first" onApply={apply} />);
  fireEvent.click(screen.getByText("Storage 槽位计算器"));
  fireEvent.click(screen.getByRole("button", { name: "计算槽位" }));
  view.rerender(<StorageSlotCalculator contextKey="other" onApply={apply} />);
  await act(async () => resolve(reply));
  expect(screen.queryByRole("button", { name: "填入槽位" })).toBeNull();
  expect(apply).not.toHaveBeenCalled();
  expect(calculateStorageSlot.mock.calls[0][1].signal.aborted).toBe(true);
});
