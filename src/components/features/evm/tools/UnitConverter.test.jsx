import React from "react";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import UnitConverter from "./UnitConverter.jsx";
import { convertEvmUnits } from "../../../../native/client.js";
vi.mock("../../../../native/client.js", () => ({ convertEvmUnits: vi.fn() }));
vi.mock("../../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("antd", () => ({
  Input: ({ suffix, ...props }) => <div><input {...props} />{suffix}</div>,
  Button: ({ children, onClick, disabled, "aria-label": label }) => <button aria-label={label} onClick={onClick} disabled={disabled}>{children}</button>,
  Space: ({ children }) => <div>{children}</div>, Alert: ({ title }) => <div role="alert">{title}</div>,
  Typography: { Title: ({ children }) => <h2>{children}</h2>, Paragraph: ({ children }) => <p>{children}</p>, Text: ({ children, role }) => <span role={role}>{children}</span> }, message: { error: vi.fn(), success: vi.fn() },
}));
beforeEach(() => { vi.useFakeTimers(); vi.resetAllMocks(); });
afterEach(() => { cleanup(); vi.clearAllTimers(); vi.useRealTimers(); });
const tick = () => act(async () => { await vi.advanceTimersByTimeAsync(200); });
it("clears obsolete conversions on edit and rejects a late response without changing the typed draft", async () => {
  let finish;
  convertEvmUnits.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "1" } }); await tick();
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "2." } });
  expect(screen.getByLabelText("Wei（整数）").value).toBe("");
  expect(screen.getByLabelText("Wei（整数）")).not.toHaveAttribute("aria-describedby");
  expect(screen.getByLabelText("Ether")).not.toHaveAttribute("aria-describedby");
  convertEvmUnits.mockResolvedValueOnce({ wei: "2000000000000000000", gwei: "2000000000", ether: "2" }); await tick();
  await act(async () => finish({ wei: "1000000000000000000", gwei: "1000000000", ether: "1" }));
  expect(screen.getByLabelText("Ether").value).toBe("2.");
  expect(screen.getByLabelText("Wei（整数）").value).toBe("2000000000000000000");
  expect(screen.getByLabelText("Wei（整数）")).toHaveAccessibleDescription("19 位整数");
});
it("shows Native precision errors persistently and clears conversions instead of leaving misleading values", async () => {
  convertEvmUnits.mockRejectedValueOnce(new Error("precision exceeded"));
  render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Gwei"), { target: { value: "1.0000000001" } }); await tick();
  expect(screen.getByRole("alert").textContent).toBe("precision exceeded");
  expect(screen.getByLabelText("Gwei")).not.toHaveAttribute("aria-describedby");
  expect(screen.getByLabelText("Gwei").value).toBe("1.0000000001");
  expect(screen.getByLabelText("Ether").value).toBe("");
  fireEvent.change(screen.getByLabelText("Gwei"), { target: { value: "" } });
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByLabelText("Wei（整数）").value).toBe("");
});

it("pauses conversion while hidden and rejects a reply from the previous activation", async () => {
  let finish; convertEvmUnits.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const view = render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "1" } }); await tick();
  view.rerender(<UnitConverter active={false} />);
  await act(async () => finish({ wei: "1000000000000000000", gwei: "1000000000", ether: "1" }));
  await tick();
  expect(screen.getByLabelText("Wei（整数）")).toHaveValue("");
  expect(convertEvmUnits).toHaveBeenCalledTimes(1);
  convertEvmUnits.mockResolvedValueOnce({ wei: "1000000000000000000", gwei: "1000000000", ether: "1" });
  view.rerender(<UnitConverter active />); await tick();
  expect(screen.getByLabelText("Ether")).toHaveValue("1");
  expect(screen.getByLabelText("Wei（整数）")).toHaveValue("1000000000000000000");
  expect(convertEvmUnits).toHaveBeenCalledTimes(2);
});

it("counts 100 Ether and its exact 21-digit Wei conversion without waiting to describe the draft", async () => {
  convertEvmUnits.mockResolvedValueOnce({ wei: "100000000000000000000", gwei: "100000000000", ether: "100" });
  render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "100" } });
  expect(screen.getByLabelText("Ether")).toHaveAccessibleDescription("3 位整数");
  expect(convertEvmUnits).not.toHaveBeenCalled();
  await tick();
  expect(screen.getByLabelText("Wei（整数）")).toHaveValue("100000000000000000000");
  expect(screen.getByLabelText("Wei（整数）")).toHaveAccessibleDescription("21 位整数");
  expect(screen.getByLabelText("Gwei")).toHaveAccessibleDescription("12 位整数");
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "" } });
  for (const label of ["Ether", "Gwei", "Wei（整数）"]) {
    expect(screen.getByLabelText(label)).toHaveValue("");
    expect(screen.getByLabelText(label)).not.toHaveAttribute("aria-describedby");
  }
});

it("counts a large integer from its string even when Number would round it to another digit length", () => {
  render(<UnitConverter />);
  const value = "999999999999999999999";
  fireEvent.change(screen.getByLabelText("Wei（整数）"), { target: { value } });
  expect(screen.getByLabelText("Wei（整数）")).toHaveValue(value);
  expect(screen.getByLabelText("Wei（整数）")).toHaveAccessibleDescription("21 位整数");
});

it.each([
  ["0", "1 位整数"],
  ["0.000100", "整数 1 位 / 小数 6 位"],
  ["000", "3 位整数（含前导零）"],
  ["001.2300", "整数 3 位 / 小数 4 位（含前导零）"],
])("counts the displayed digits of %s including explicitly labeled leading zeros", (value, description) => {
  render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value } });
  expect(screen.getByLabelText("Ether")).toHaveAccessibleDescription(description);
});

it.each(["", "1e18", "12x", "-1", ".", "1.", "0.1234567890123456789"])("omits a digit description for incomplete or invalid input %s", value => {
  render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value } });
  expect(screen.getByLabelText("Ether")).not.toHaveAttribute("aria-describedby");
});

it("removes old result counts immediately and ignores a late conversion after clearing", async () => {
  let finish;
  convertEvmUnits.mockResolvedValueOnce({ wei: "100000000000000000000", gwei: "100000000000", ether: "100" })
    .mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "100" } }); await tick();
  expect(screen.getByLabelText("Wei（整数）")).toHaveAccessibleDescription("21 位整数");
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "2" } });
  expect(screen.getByLabelText("Ether")).toHaveAccessibleDescription("1 位整数");
  expect(screen.getByLabelText("Wei（整数）")).not.toHaveAttribute("aria-describedby");
  await tick();
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "" } });
  await act(async () => finish({ wei: "2000000000000000000", gwei: "2000000000", ether: "2" }));
  for (const label of ["Ether", "Gwei", "Wei（整数）"]) {
    expect(screen.getByLabelText(label)).toHaveValue("");
    expect(screen.getByLabelText(label)).not.toHaveAttribute("aria-describedby");
  }
});
