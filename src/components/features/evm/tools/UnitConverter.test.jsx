import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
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
beforeEach(() => { vi.useFakeTimers(); vi.clearAllMocks(); });
afterEach(() => vi.useRealTimers());
const tick = () => act(async () => { await vi.advanceTimersByTimeAsync(200); });
it("clears obsolete conversions on edit and rejects a late response without changing the typed draft", async () => {
  let finish;
  convertEvmUnits.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "1" } }); await tick();
  fireEvent.change(screen.getByLabelText("Ether"), { target: { value: "2." } });
  expect(screen.getByLabelText("Wei（整数）").value).toBe("");
  convertEvmUnits.mockResolvedValueOnce({ wei: "2000000000000000000", gwei: "2000000000", ether: "2" }); await tick();
  await act(async () => finish({ wei: "1000000000000000000", gwei: "1000000000", ether: "1" }));
  expect(screen.getByLabelText("Ether").value).toBe("2.");
  expect(screen.getByLabelText("Wei（整数）").value).toBe("2000000000000000000");
});
it("shows Native precision errors persistently and clears conversions instead of leaving misleading values", async () => {
  convertEvmUnits.mockRejectedValueOnce(new Error("precision exceeded"));
  render(<UnitConverter />);
  fireEvent.change(screen.getByLabelText("Gwei"), { target: { value: "1.0000000001" } }); await tick();
  expect(screen.getByRole("alert").textContent).toBe("precision exceeded");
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
