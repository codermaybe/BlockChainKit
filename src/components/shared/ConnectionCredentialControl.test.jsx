import React from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { bindConnectionCredential, forgetConnectionCredential, getConnectionStatus } from "../../native/client.js";
import ConnectionCredentialControl from "./ConnectionCredentialControl.jsx";
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ bindConnectionCredential: vi.fn(), forgetConnectionCredential: vi.fn(), getConnectionStatus: vi.fn() }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, disabled }) => <button onClick={onClick} disabled={disabled}>{children}</button>,
  Space: ({ children }) => <div>{children}</div>,
  Input: { Password: (props) => <input type="password" aria-label={props["aria-label"]} value={props.value} onChange={props.onChange} disabled={props.disabled} /> },
  Typography: { Text: ({ children }) => <span>{children}</span> },
}));
const profile = { family: "explorer", endpoint: "https://api.etherscan.io/v2/api" };
const status = (revision, has_credential = false) => ({ profile, revision, has_credential, fingerprint: has_credential ? "sha256:public-fingerprint" : null });
beforeEach(() => { vi.resetAllMocks(); getConnectionStatus.mockResolvedValue(status(0)); });
it("submits once through isolated input, clears the draft immediately, and forgets without exposing a key", async () => {
  let finish;
  bindConnectionCredential.mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
  forgetConnectionCredential.mockResolvedValue(status(2));
  render(<ConnectionCredentialControl {...profile} />);
  await waitFor(() => expect(getConnectionStatus).toHaveBeenCalled());
  const input = screen.getByLabelText("连接凭据");
  fireEvent.change(input, { target: { value: "draft-session-secret" } });
  fireEvent.click(screen.getByText("绑定到 Rust 会话"));
  expect(bindConnectionCredential).toHaveBeenCalledWith(profile, "draft-session-secret");
  expect(input.value).toBe("");
  finish(status(1, true));
  await screen.findByText(/本次会话已绑定/);
  expect(document.body.textContent).not.toContain("draft-session-secret");
  fireEvent.click(screen.getByText("忘记凭据"));
  await waitFor(() => expect(forgetConnectionCredential).toHaveBeenCalledWith(profile));
  await screen.findByText("本次会话未绑定凭据");
});
it("drops drafts on profile changes and ignores a late reply from a closed credential input", async () => {
  let finish;
  bindConnectionCredential.mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
  const view = render(<ConnectionCredentialControl {...profile} />);
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "session-secret" } });
  fireEvent.click(screen.getByText("绑定到 Rust 会话"));
  view.rerender(<ConnectionCredentialControl family="evm_rpc" endpoint="https://rpc.example/{credential}" />);
  expect(screen.getByLabelText("连接凭据").value).toBe("");
  finish(status(1, true));
  await waitFor(() => expect(getConnectionStatus).toHaveBeenCalledWith({ family: "evm_rpc", endpoint: "https://rpc.example/{credential}" }));
  expect(screen.queryByText(/本次会话已绑定/)).toBeNull();
  expect(forgetConnectionCredential).not.toHaveBeenCalled();
});
it("does not let an older status query overwrite a completed binding", async () => {
  let oldStatus;
  getConnectionStatus.mockImplementationOnce(() => new Promise((resolve) => { oldStatus = resolve; }));
  bindConnectionCredential.mockResolvedValue(status(2, true));
  render(<ConnectionCredentialControl {...profile} />);
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "session-secret" } });
  fireEvent.click(screen.getByText("绑定到 Rust 会话"));
  await screen.findByText(/本次会话已绑定/);
  oldStatus(status(0));
  await Promise.resolve();
  expect(screen.getByText(/本次会话已绑定/)).toBeTruthy();
});

it("keeps a failed bind visible when background status polling succeeds", async () => {
  vi.useFakeTimers();
  try {
    bindConnectionCredential.mockRejectedValue(new Error("Session capacity reached"));
    render(<ConnectionCredentialControl {...profile} />);
    await act(async () => {});
    fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "session-secret" } });
    await act(async () => { fireEvent.click(screen.getByText("绑定到 Rust 会话")); });
    expect(screen.getByText("Session capacity reached")).toBeTruthy();
    await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
    expect(screen.getByText("Session capacity reached")).toBeTruthy();
  } finally { vi.useRealTimers(); }
});
