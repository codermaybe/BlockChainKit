import React from "react";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { bindConnectionCredential, forgetConnectionCredential, getConnectionStatus } from "../../native/client.js";
import { isNativeRuntimeAvailable } from "../../native/runtime.js";
import { ToolActivityProvider } from "../../state/ToolLifecycleContext.jsx";
import ConnectionCredentialControl from "./ConnectionCredentialControl.jsx";
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ bindConnectionCredential: vi.fn(), forgetConnectionCredential: vi.fn(), getConnectionStatus: vi.fn() }));
vi.mock("../../native/runtime.js", async (importOriginal) => ({ ...await importOriginal(), isNativeRuntimeAvailable: vi.fn() }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, disabled }) => <button onClick={onClick} disabled={disabled}>{children}</button>,
  Space: ({ children }) => <div>{children}</div>,
  Input: { Password: (props) => <input type="password" aria-label={props["aria-label"]} value={props.value} onChange={props.onChange} disabled={props.disabled} /> },
  Typography: { Text: ({ children }) => <span>{children}</span> },
}));
const profile = { family: "explorer", endpoint: "https://api.etherscan.io/v2/api" };
const status = (revision, has_credential = false) => ({ profile, revision, has_credential, fingerprint: has_credential ? "sha256:public-fingerprint" : null });
beforeEach(() => { vi.resetAllMocks(); isNativeRuntimeAvailable.mockReturnValue(true); getConnectionStatus.mockResolvedValue(status(0)); });

it("explains browser preview limitations without querying credentials on mount, focus, chain changes, or activation", () => {
  isNativeRuntimeAvailable.mockReturnValue(false);
  const view = render(<ConnectionCredentialControl {...profile} />);
  expect(screen.getByRole("alert").textContent).toContain("桌面应用的 Native 运行时");
  expect(screen.getByLabelText("连接凭据").disabled).toBe(true);
  expect(screen.getByText("绑定凭据").disabled).toBe(true);
  fireEvent.click(screen.getByText("绑定凭据"));
  fireEvent(window, new Event("focus"));
  view.rerender(<ConnectionCredentialControl family="evm_rpc" endpoint="https://rpc.example/{credential}" />);
  fireEvent(window, new Event("focus"));
  view.rerender(<ConnectionCredentialControl {...profile} active={false} />);
  expect(screen.queryByRole("alert")).toBeNull();
  view.rerender(<ConnectionCredentialControl {...profile} />);
  expect(screen.getByRole("alert").textContent).toContain("浏览器预览不支持 Native 功能");
  expect(getConnectionStatus).not.toHaveBeenCalled();
  expect(bindConnectionCredential).not.toHaveBeenCalled();
  expect(forgetConnectionCredential).not.toHaveBeenCalled();
});
it("submits once through isolated input, clears the draft immediately, and forgets without exposing a key", async () => {
  let finish;
  bindConnectionCredential.mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
  forgetConnectionCredential.mockResolvedValue(status(2));
  render(<ConnectionCredentialControl {...profile} />);
  await waitFor(() => expect(getConnectionStatus).toHaveBeenCalled());
  const input = screen.getByLabelText("连接凭据");
  fireEvent.change(input, { target: { value: "draft-session-secret" } });
  fireEvent.click(screen.getByText("绑定凭据"));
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
  fireEvent.click(screen.getByText("绑定凭据"));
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
  fireEvent.click(screen.getByText("绑定凭据"));
  await screen.findByText(/本次会话已绑定/);
  oldStatus(status(0));
  await Promise.resolve();
  expect(screen.getByText(/本次会话已绑定/)).toBeTruthy();
});

it("keeps a failed bind visible when a focus refresh succeeds", async () => {
  bindConnectionCredential.mockRejectedValue(new Error("Session capacity reached"));
  render(<ConnectionCredentialControl {...profile} />);
  await act(async () => {});
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "session-secret" } });
  await act(async () => { fireEvent.click(screen.getByText("绑定凭据")); });
  expect(screen.getByText("Session capacity reached")).toBeTruthy();
  await act(async () => { window.dispatchEvent(new Event("focus")); });
  expect(getConnectionStatus).toHaveBeenCalledTimes(2);
  expect(screen.getByText("Session capacity reached")).toBeTruthy();
});

it("keeps a bound credential compact, cancels replacement without forgetting, and prevents same-tick double binding", async () => {
  getConnectionStatus.mockResolvedValue(status(1, true));
  let finish;
  bindConnectionCredential.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  render(<ConnectionCredentialControl {...profile} />);
  await screen.findByText(/本次会话已绑定/);
  expect(screen.queryByLabelText("连接凭据")).toBeNull();
  fireEvent.click(screen.getByText("替换"));
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "discard-me" } });
  fireEvent.click(screen.getByText("取消替换"));
  expect(screen.queryByLabelText("连接凭据")).toBeNull();
  expect(forgetConnectionCredential).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("替换"));
  expect(screen.getByLabelText("连接凭据")).toHaveValue("");
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "replacement" } });
  const button = screen.getByText("绑定凭据");
  await act(async () => { button.click(); button.click(); });
  expect(bindConnectionCredential).toHaveBeenCalledTimes(1);
  await act(async () => finish(status(2, true)));
  expect(screen.queryByLabelText("连接凭据")).toBeNull();
});

it("does not poll in the background and refreshes only when the window regains focus", async () => {
  vi.useFakeTimers();
  const view = render(<ConnectionCredentialControl {...profile} />);
  try {
    await act(async () => {});
    expect(getConnectionStatus).toHaveBeenCalledTimes(1);
    await act(async () => { await vi.advanceTimersByTimeAsync(15000); });
    expect(getConnectionStatus).toHaveBeenCalledTimes(1);
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    expect(getConnectionStatus).toHaveBeenCalledTimes(2);
  } finally { view.unmount(); vi.useRealTimers(); }
});

it("refreshes other active controls only for the same family and endpoint after binding and forgetting", async () => {
  let authoritative = status(0);
  getConnectionStatus.mockImplementation(async (request) => request.family === profile.family && request.endpoint === profile.endpoint ? authoritative : { ...status(0), profile: request });
  bindConnectionCredential.mockImplementation(async () => { authoritative = status(1, true); return authoritative; });
  forgetConnectionCredential.mockImplementation(async () => { authoritative = status(2); return authoritative; });
  render(<>
    <section aria-label="first"><ConnectionCredentialControl {...profile} /></section>
    <section aria-label="second"><ConnectionCredentialControl {...profile} /></section>
    <section aria-label="other-family"><ConnectionCredentialControl {...profile} family="evm_rpc" /></section>
    <section aria-label="other-endpoint"><ConnectionCredentialControl {...profile} endpoint="https://other.example" /></section>
  </>);
  await act(async () => {});
  const first = within(screen.getByRole("region", { name: "first" }));
  const second = within(screen.getByRole("region", { name: "second" }));
  fireEvent.change(first.getByLabelText("连接凭据"), { target: { value: "synthetic-credential" } });
  fireEvent.click(first.getByText("绑定凭据"));
  await second.findByText(/本次会话已绑定/);
  expect(within(screen.getByRole("region", { name: "other-family" })).getByText("本次会话未绑定凭据")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "other-endpoint" })).getByText("本次会话未绑定凭据")).toBeInTheDocument();
  expect(getConnectionStatus.mock.calls.filter(([request]) => request.family !== profile.family || request.endpoint !== profile.endpoint)).toHaveLength(2);
  fireEvent.click(second.getByText("忘记凭据"));
  await first.findByText("本次会话未绑定凭据");
});

it("drops hidden drafts and ignores late status replies before reloading authoritative state on return", async () => {
  let finish;
  getConnectionStatus.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const view = render(<ConnectionCredentialControl {...profile} />);
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "hidden-draft" } });
  view.rerender(<ConnectionCredentialControl {...profile} active={false} />);
  expect(screen.queryByDisplayValue("hidden-draft")).toBeNull();
  await act(async () => { finish(status(9, true)); window.dispatchEvent(new Event("focus")); });
  expect(getConnectionStatus).toHaveBeenCalledTimes(1);
  expect(screen.queryByText(/本次会话已绑定/)).toBeNull();
  view.rerender(<ConnectionCredentialControl {...profile} active />);
  await screen.findByText("本次会话未绑定凭据");
  expect(screen.getByLabelText("连接凭据")).toHaveValue("");
  expect(getConnectionStatus).toHaveBeenCalledTimes(2);
});

it("inherits inactive tool state without querying, then reloads authority on every activation", async () => {
  const content = (active) => <ToolActivityProvider active={active}><ConnectionCredentialControl {...profile} active /></ToolActivityProvider>;
  const view = render(content(false));
  await act(async () => { window.dispatchEvent(new Event("focus")); });
  expect(getConnectionStatus).not.toHaveBeenCalled();
  expect(screen.queryByLabelText("连接凭据")).toBeNull();
  view.rerender(content(true)); await screen.findByText("本次会话未绑定凭据");
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "discard-on-hide" } });
  view.rerender(content(false));
  expect(screen.queryByDisplayValue("discard-on-hide")).toBeNull();
  getConnectionStatus.mockResolvedValue(status(3, true));
  await act(async () => { window.dispatchEvent(new Event("focus")); });
  expect(getConnectionStatus).toHaveBeenCalledTimes(1);
  view.rerender(content(true)); await screen.findByText(/本次会话已绑定/);
  expect(getConnectionStatus).toHaveBeenCalledTimes(2);
  expect(screen.queryByLabelText("连接凭据")).toBeNull();
});

it.each(["bind", "forget"])("notifies active peers after %s succeeds even when the originating control unmounted", async (action) => {
  let finish; let authoritative = status(1, action === "forget");
  getConnectionStatus.mockImplementation(async () => authoritative);
  const mutation = action === "bind" ? bindConnectionCredential : forgetConnectionCredential;
  mutation.mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
  const tree = (show) => <>
    {show && <section aria-label="origin"><ConnectionCredentialControl {...profile} /></section>}
    <section aria-label="peer"><ConnectionCredentialControl {...profile} /></section>
    <ConnectionCredentialControl {...profile} active={false} />
  </>;
  const view = render(tree(true)); await act(async () => {});
  expect(getConnectionStatus).toHaveBeenCalledTimes(2);
  const origin = within(screen.getByRole("region", { name: "origin" }));
  const peer = within(screen.getByRole("region", { name: "peer" }));
  if (action === "bind") fireEvent.change(origin.getByLabelText("连接凭据"), { target: { value: "synthetic-credential" } });
  fireEvent.click(origin.getByText(action === "bind" ? "绑定凭据" : "忘记凭据"));
  view.rerender(tree(false));
  authoritative = status(2, action === "bind");
  await act(async () => finish(authoritative));
  expect(getConnectionStatus).toHaveBeenCalledTimes(3);
  if (action === "bind") expect(peer.getByText(/本次会话已绑定/)).toBeInTheDocument();
  else expect(peer.getByText("本次会话未绑定凭据")).toBeInTheDocument();
});

it("does not notify peers after a rejected mutation and allows a later explicit bind", async () => {
  let authoritative = status(0);
  getConnectionStatus.mockImplementation(async () => authoritative);
  bindConnectionCredential.mockRejectedValueOnce(new Error("Session capacity reached"))
    .mockImplementationOnce(async () => { authoritative = status(1, true); return authoritative; });
  render(<>
    <section aria-label="origin"><ConnectionCredentialControl {...profile} /></section>
    <section aria-label="peer"><ConnectionCredentialControl {...profile} /></section>
  </>); await act(async () => {});
  const origin = within(screen.getByRole("region", { name: "origin" }));
  const peer = within(screen.getByRole("region", { name: "peer" }));
  fireEvent.change(origin.getByLabelText("连接凭据"), { target: { value: "first-attempt" } });
  fireEvent.click(origin.getByText("绑定凭据"));
  await origin.findByRole("alert");
  expect(getConnectionStatus).toHaveBeenCalledTimes(2);
  expect(peer.getByText("本次会话未绑定凭据")).toBeInTheDocument();
  expect(origin.getByLabelText("连接凭据")).toHaveValue("");
  fireEvent.change(origin.getByLabelText("连接凭据"), { target: { value: "second-attempt" } });
  fireEvent.click(origin.getByText("绑定凭据"));
  await peer.findByText(/本次会话已绑定/);
  expect(origin.queryByRole("alert")).toBeNull();
});

it("coalesces focus invalidations during a read and discards its obsolete failure", async () => {
  let fail;
  getConnectionStatus.mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; }))
    .mockResolvedValue(status(2, true));
  render(<ConnectionCredentialControl {...profile} />);
  act(() => { window.dispatchEvent(new Event("focus")); window.dispatchEvent(new Event("focus")); window.dispatchEvent(new Event("focus")); });
  expect(getConnectionStatus).toHaveBeenCalledTimes(1);
  await act(async () => fail(new Error("obsolete status failure")));
  await screen.findByText(/本次会话已绑定/);
  expect(getConnectionStatus).toHaveBeenCalledTimes(2);
  expect(screen.queryByRole("alert")).toBeNull();
});

it("re-queries a peer when binding invalidates its still-pending initial read", async () => {
  let finishRead; let authoritative = status(0);
  getConnectionStatus.mockImplementationOnce(async () => authoritative)
    .mockImplementationOnce(() => new Promise((resolve) => { finishRead = resolve; }))
    .mockImplementation(async () => authoritative);
  bindConnectionCredential.mockImplementation(async () => { authoritative = status(2, true); return authoritative; });
  render(<>
    <section aria-label="origin"><ConnectionCredentialControl {...profile} /></section>
    <section aria-label="peer"><ConnectionCredentialControl {...profile} /></section>
  </>); await act(async () => {});
  const origin = within(screen.getByRole("region", { name: "origin" }));
  const peer = within(screen.getByRole("region", { name: "peer" }));
  fireEvent.change(origin.getByLabelText("连接凭据"), { target: { value: "synthetic-credential" } });
  fireEvent.click(origin.getByText("绑定凭据")); await origin.findByText(/本次会话已绑定/);
  await act(async () => finishRead(status(0)));
  await peer.findByText(/本次会话已绑定/);
  expect(getConnectionStatus).toHaveBeenCalledTimes(4);
});

it("defers focus refreshes while binding and keeps the mutation failure visible after the refresh", async () => {
  let fail;
  bindConnectionCredential.mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; }));
  render(<ConnectionCredentialControl {...profile} />); await act(async () => {});
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "synthetic-credential" } });
  fireEvent.click(screen.getByText("绑定凭据"));
  act(() => { window.dispatchEvent(new Event("focus")); window.dispatchEvent(new Event("focus")); });
  expect(getConnectionStatus).toHaveBeenCalledTimes(1);
  await act(async () => fail(new Error("binding rejected")));
  expect(getConnectionStatus).toHaveBeenCalledTimes(2);
  expect(screen.getByRole("alert")).toHaveTextContent("binding rejected");
  expect(screen.getByLabelText("连接凭据")).toHaveValue("");
});

it("does not display a closed view's failed mutation after the same tool is reactivated", async () => {
  let fail;
  bindConnectionCredential.mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; }));
  const view = render(<ConnectionCredentialControl {...profile} />); await act(async () => {});
  fireEvent.change(screen.getByLabelText("连接凭据"), { target: { value: "synthetic-credential" } });
  fireEvent.click(screen.getByText("绑定凭据"));
  view.rerender(<ConnectionCredentialControl {...profile} active={false} />);
  view.rerender(<ConnectionCredentialControl {...profile} active />);
  await screen.findByText("本次会话未绑定凭据");
  await act(async () => fail(new Error("obsolete mutation failure")));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(getConnectionStatus).toHaveBeenCalledTimes(2);
  expect(screen.getByLabelText("连接凭据")).toHaveValue("");
});
