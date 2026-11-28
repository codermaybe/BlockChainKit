import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import TransactionReplacement from "./TransactionReplacement.jsx";
import { prepareTransactionReplacement } from "../../native/advancedTransfer.js";
import { importSessionIdentity, revokeSessionIdentity } from "../../native/client.js";
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/advancedTransfer.js", () => ({ prepareTransactionReplacement: vi.fn() }));
vi.mock("../../native/client.js", () => ({ importSessionIdentity: vi.fn(), revokeSessionIdentity: vi.fn() }));
vi.mock("./SensitiveField.jsx", () => ({ default: ({ value, setValue, disabled }) => <input aria-label="Signing draft" value={value} disabled={disabled} onChange={event => setValue(event.target.value)} /> }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, loading, disabled, "aria-label": label }) => <button aria-label={label} onClick={onClick} disabled={loading || disabled}>{children}</button>,
  Input: ({ value, onChange, disabled, "aria-label": label }) => <input aria-label={label} value={value} onChange={onChange} disabled={disabled} />,
}));
const operation = { id: 7, plan_snapshot: { endpoint: "https://rpc.example", transaction: { chain_id: "1", from: "original-sender" } } };
beforeEach(() => { vi.resetAllMocks(); importSessionIdentity.mockResolvedValue({ reference: "original-identity", address: "original-sender" }); });
it("requires a signing identity, prepares once with 20 percent and never broadcasts", async () => {
  const onPrepared = vi.fn(); let finish;
  prepareTransactionReplacement.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  render(<TransactionReplacement operation={operation} action="cancel" onPrepared={onPrepared} />);
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  const button = screen.getByText("准备 0 原生币自转取消");
  await act(async () => { button.click(); button.click(); });
  expect(prepareTransactionReplacement).toHaveBeenCalledTimes(1);
  expect(prepareTransactionReplacement).toHaveBeenCalledWith(expect.objectContaining({ operation, action: "cancel", feeIncreasePercent: "20", identityRef: "original-identity" }), { signal: expect.any(AbortSignal) });
  expect(onPrepared).not.toHaveBeenCalled();
  await act(async () => finish({ id: 8, state: "prepared" }));
  expect(onPrepared).toHaveBeenCalledWith({ id: 8, state: "prepared" });
});
it("ignores a late quote after hiding and clears the secret", async () => {
  let finish; const onPrepared = vi.fn();
  prepareTransactionReplacement.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const view = render(<TransactionReplacement operation={operation} action="speed_up" onPrepared={onPrepared} />);
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("准备同 Nonce 加速")));
  const signal = prepareTransactionReplacement.mock.calls[0][1].signal;
  view.rerender(<TransactionReplacement operation={operation} action="speed_up" onPrepared={onPrepared} active={false} />);
  expect(signal.aborted).toBe(true);
  await act(async () => finish({ id: 8, state: "prepared" }));
  expect(onPrepared).not.toHaveBeenCalled();
  expect(revokeSessionIdentity).not.toHaveBeenCalled();
});
it("preserves the request claim after a lost preparation response", async () => {
  prepareTransactionReplacement.mockRejectedValueOnce(new Error("reply lost")).mockResolvedValueOnce({ id: 8 });
  render(<TransactionReplacement operation={operation} action="speed_up" onPrepared={vi.fn()} />);
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("准备同 Nonce 加速")));
  expect(screen.getByRole("alert")).toHaveTextContent("reply lost");
  await act(async () => fireEvent.click(screen.getByText("准备同 Nonce 加速")));
  expect(prepareTransactionReplacement.mock.calls[1][0].requestId).toBe(prepareTransactionReplacement.mock.calls[0][0].requestId);
  expect(importSessionIdentity).toHaveBeenCalledTimes(1);
});
it("allows an explicit new quote after the old read preparation failed durably", async () => {
  prepareTransactionReplacement.mockRejectedValueOnce(Object.assign(new Error("estimate failed"), {
    operation: { id: 8, state: "failed", plan_snapshot: { kind: "evm_write_preparation" } },
  })).mockResolvedValueOnce({ id: 9 });
  render(<TransactionReplacement operation={operation} action="speed_up" onPrepared={vi.fn()} />);
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("准备同 Nonce 加速")));
  await act(async () => fireEvent.click(screen.getByText("准备同 Nonce 加速")));
  expect(prepareTransactionReplacement.mock.calls[1][0].requestId).not.toBe(prepareTransactionReplacement.mock.calls[0][0].requestId);
});
