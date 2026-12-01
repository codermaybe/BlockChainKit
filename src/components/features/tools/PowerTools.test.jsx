import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import PowerTools from "./PowerTools.jsx";
import { computePowerTool, deriveEphemeralAccounts, startVanity, pollVanity, cancelVanity } from "../../../native/powerTools.js";
vi.mock("../../../state/TaskCenterContext.jsx", () => ({ OperationLink: ({ id }) => <span>Operation #{id}</span> }));
vi.mock("../../../native/powerTools.js", () => ({ computePowerTool: vi.fn(), inspectSignatureComponents: vi.fn(), deriveEphemeralAccounts: vi.fn(), startVanity: vi.fn(), pollVanity: vi.fn(), cancelVanity: vi.fn() }));
vi.mock("../../kit/workspace.jsx", () => ({
  ToolLayout: ({ form, result }) => <>{form}{result}</>, FormPanel: ({ children, footer }) => <>{children}{footer}</>, FormSection: ({ children }) => <>{children}</>, Field: ({ children }) => <>{children}</>, Hint: ({ children }) => <p>{children}</p>, Mono: ({ children }) => <span>{children}</span>, ResultPanel: ({ children }) => <>{children}</>, TechDetails: ({ children }) => <>{typeof children === "function" ? children() : children}</>,
}));
vi.mock("antd", () => {
  const Input = ({ "aria-label": label, value, onChange, readOnly, type }) => <input aria-label={label} value={value} onChange={onChange} readOnly={readOnly} type={type} />;
  Input.Password = function Password(props) { return <Input {...props} type="password" />; };
  return { Input, InputNumber: ({ value, onChange, "aria-label": label }) => <input aria-label={label} type="number" value={value} onChange={event => onChange(Number(event.target.value))} />,
    Select: ({ value, options, onChange, "aria-label": label }) => <select aria-label={label} value={value} onChange={event => onChange(event.target.value)}>{options.map(item => <option key={item.value} value={item.value}>{item.label}</option>)}</select>,
    Button: ({ children, disabled, onClick }) => <button disabled={disabled} onClick={onClick}>{children}</button>, Alert: ({ title }) => <p role="alert">{title}</p> };
});
beforeEach(() => { vi.resetAllMocks(); cancelVanity.mockResolvedValue({ status: "cancelled" }); });
const select = mode => fireEvent.change(screen.getByLabelText("Local tool"), { target: { value: mode } });
it("keeps exact decimal amounts as strings and dispatches only the selected tool", async () => {
  computePowerTool.mockResolvedValue({ output: "9007199254740993123456", details: [] });
  render(<PowerTools />);
  fireEvent.change(screen.getByLabelText("Input"), { target: { value: "9007199254740993.123456" } });
  fireEvent.change(screen.getByLabelText("Token decimals"), { target: { value: "6" } });
  await act(async () => fireEvent.click(screen.getByText("Calculate locally")));
  expect(computePowerTool).toHaveBeenCalledWith({ kind: "units", input: "9007199254740993.123456", decimals: 6, direction: "to_base" });
  expect(deriveEphemeralAccounts).not.toHaveBeenCalled(); expect(startVanity).not.toHaveBeenCalled();
});
it("uses mnemonic once and clears both sensitive fields and output on hiding", async () => {
  deriveEphemeralAccounts.mockResolvedValue({ accounts: [{ path: "m/44'/60'/0'/0/0", address: "derived-address" }] });
  const view = render(<PowerTools />); select("hd");
  fireEvent.change(screen.getByLabelText("Mnemonic (ephemeral)"), { target: { value: "synthetic mnemonic" } });
  fireEvent.change(screen.getByLabelText("BIP-39 passphrase"), { target: { value: "ephemeral passphrase" } });
  await act(async () => fireEvent.click(screen.getByText("Derive 20 accounts locally")));
  expect(deriveEphemeralAccounts).toHaveBeenCalledWith({ mnemonic: "synthetic mnemonic", passphrase: "ephemeral passphrase" });
  expect(screen.getByLabelText("Mnemonic (ephemeral)")).toHaveValue(""); expect(screen.getByText("derived-address")).toBeVisible();
  view.rerender(<PowerTools active={false} />);
  expect(screen.queryByText("derived-address")).toBeNull(); expect(screen.getByLabelText("BIP-39 passphrase")).toHaveValue("");
});
it("cancels a vanity job which starts after the page is hidden", async () => {
  let finish; startVanity.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const view = render(<PowerTools />); select("vanity");
  await act(async () => fireEvent.click(screen.getByText("Start bounded search")));
  view.rerender(<PowerTools active={false} />);
  await act(async () => finish({ job_id: "late-job" }));
  expect(cancelVanity).toHaveBeenCalledWith("late-job"); expect(pollVanity).not.toHaveBeenCalled();
});
it("masks the found key and never puts it in diagnostic details", async () => {
  startVanity.mockResolvedValue({ job_id: "job" }); pollVanity.mockResolvedValue({ status: "found", address: "found-address", private_key: "private-key-result", attempts: "1", elapsed_ms: 2 });
  render(<PowerTools />); select("vanity"); await act(async () => fireEvent.click(screen.getByText("Start bounded search")));
  expect(screen.getByLabelText("Found private key")).toHaveAttribute("type", "password");
  expect(screen.queryByText(/private-key-result/)).toBeNull();
});

it("reuses the request id after a lost start reply without spawning a second search", async () => {
  startVanity.mockRejectedValueOnce(new Error("reply lost")).mockResolvedValueOnce({ job_id: "8" });
  pollVanity.mockResolvedValue({ job_id: "8", status: "exhausted", attempts: "10", elapsed_ms: 1 });
  render(<PowerTools />); select("vanity");
  await act(async () => fireEvent.click(screen.getByText("Start bounded search")));
  const requestId = startVanity.mock.calls[0][0].request_id;
  await act(async () => fireEvent.click(screen.getByText("Start bounded search")));
  expect(startVanity.mock.calls[1][0].request_id).toBe(requestId);
});

it("keeps a vanity job alive across renders and ignores its reply after hiding", async () => {
  let finish;
  startVanity.mockResolvedValue({ job_id: "active-job" });
  pollVanity.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const view = render(<PowerTools />); select("vanity");
  await act(async () => fireEvent.click(screen.getByText("Start bounded search")));
  view.rerender(<PowerTools />);
  expect(cancelVanity).not.toHaveBeenCalled();
  expect(pollVanity).toHaveBeenCalledTimes(1);
  view.rerender(<PowerTools active={false} />);
  expect(cancelVanity).toHaveBeenCalledWith("active-job");
  await act(async () => finish({ status: "found", address: "stale-address", private_key: "stale-key" }));
  expect(screen.queryByText("stale-address")).toBeNull();
  expect(screen.queryByLabelText("Found private key")).toBeNull();
});

it("cancels a vanity job whose start reply arrives after unmount", async () => {
  let finish;
  startVanity.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const view = render(<PowerTools />); select("vanity");
  await act(async () => fireEvent.click(screen.getByText("Start bounded search")));
  view.unmount();
  await act(async () => finish({ job_id: "unmounted-job" }));
  expect(cancelVanity).toHaveBeenCalledWith("unmounted-job");
  expect(pollVanity).not.toHaveBeenCalled();
});
