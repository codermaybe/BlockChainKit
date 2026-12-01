import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import ContractSourceControl from "./ContractSourceControl.jsx";
import { listen } from "@tauri-apps/api/event";
import { scanAbiDirectory, startAbiWatch, stopAbiWatch, readDirectoryAbi } from "../../native/abiDirectory.js";
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
vi.mock("../../native/abiDirectory.js", () => ({ scanAbiDirectory: vi.fn(), startAbiWatch: vi.fn(), stopAbiWatch: vi.fn(), readDirectoryAbi: vi.fn(), readAbiFile: vi.fn(), readDirectoryDeployment: vi.fn(), listenAbiDirectoryChanges: callback => listen("abi-directory-changed", callback) }));
vi.mock("../../native/fileDialog.js", () => ({ chooseAbiDirectory: vi.fn(), chooseAbiFile: vi.fn() }));
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
vi.mock("../kit/workspace.jsx", () => ({ Field: ({ children }) => <>{children}</>, TechDetails: ({ summary }) => <details><summary>{summary}</summary></details> }));
vi.mock("antd", () => {
  const Input = ({ value, onChange, disabled, "aria-label": label }) => <input aria-label={label} value={value} disabled={disabled} onChange={onChange} />;
  Input.TextArea = Input;
  const Select = ({ value, options, onChange, disabled, "aria-label": label }) => <select aria-label={label} value={value ?? ""} disabled={disabled} onChange={event => onChange(event.target.value)}><option value="">Choose</option>{options.map(item => <option key={item.value} value={item.value}>{item.label}</option>)}</select>;
  return { Input, Select, Segmented: Select, Button: ({ children, disabled, onClick }) => <button disabled={disabled} onClick={onClick}>{children}</button>, Alert: ({ title }) => <p role="alert">{title}</p> };
});
const first = { scan_id: "scan-1", root: "/project", entries: [{ relative_path: "Token.json", file_digest: "digest", contract_name: "Token" }], skipped: {} };
let changed;
beforeEach(() => {
  vi.resetAllMocks(); listen.mockImplementation(async (_, callback) => { changed = callback; return vi.fn(); });
  scanAbiDirectory.mockResolvedValue(first); startAbiWatch.mockResolvedValue({ watch_id: "watch-1", scan_id: "scan-1" }); stopAbiWatch.mockResolvedValue();
});
async function scan() {
  fireEvent.change(screen.getByLabelText("ABI source"), { target: { value: "directory" } });
  fireEvent.change(screen.getByLabelText("ABI directory"), { target: { value: "/project" } });
  await act(async () => fireEvent.click(screen.getByText("Scan")));
}
it("clears selected ABI/write drafts immediately before rescanning, never auto-reselects", async () => {
  const apply = vi.fn(); render(<ContractSourceControl presets={[]} value={{ abi: "old ABI" }} onApply={apply} />); await scan();
  expect(startAbiWatch).toHaveBeenCalledWith("scan-1"); apply.mockClear();
  let finish; scanAbiDirectory.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  await act(async () => changed({ payload: { watch_id: "watch-1", scan_id: "scan-1", sequence: 1, kind: "changed" } }));
  expect(apply).toHaveBeenCalledWith({ abi: "", source: null, label: "" }); expect(readDirectoryAbi).not.toHaveBeenCalled();
  await act(async () => finish({ ...first, scan_id: "scan-2" }));
  expect(readDirectoryAbi).not.toHaveBeenCalled(); expect(stopAbiWatch).toHaveBeenCalledWith("watch-1");
});
it("reports a stopped watch and clears stale ABI on native watcher error", async () => {
  const apply = vi.fn(); render(<ContractSourceControl presets={[]} value={{ abi: "old ABI" }} onApply={apply} />); await scan(); apply.mockClear();
  await act(async () => changed({ payload: { watch_id: "watch-1", scan_id: "scan-1", sequence: 1, kind: "error" } }));
  expect(apply).toHaveBeenCalledWith({ abi: "", source: null, label: "" });
  expect(screen.getByText(/Directory watch stopped/)).toBeVisible(); expect(stopAbiWatch).toHaveBeenCalledWith("watch-1");
  expect(scanAbiDirectory).toHaveBeenCalledTimes(1);
});
