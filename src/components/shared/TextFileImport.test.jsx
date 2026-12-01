import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import TextFileImport from "./TextFileImport.jsx";
import { chooseTextFile } from "../../native/fileDialog.js";
import { readDraftText } from "../../native/scratchpad.js";
vi.mock("../../native/fileDialog.js", () => ({ chooseTextFile: vi.fn() }));
vi.mock("../../native/scratchpad.js", () => ({ readDraftText: vi.fn() }));
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
beforeEach(() => vi.resetAllMocks());
it("only imports after a click and rejects late file data when the draft changed", async () => {
  let finish; readDraftText.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const onImport = vi.fn(); const view = render(<TextFileImport onImport={onImport} draftKey="a" />);
  fireEvent.click(screen.getByRole("button", { name: "编辑路径" }));
  fireEvent.change(screen.getByLabelText("本地文件路径"), { target: { value: "/tmp/input.csv" } });
  expect(readDraftText).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "读取到草稿" }));
  view.rerender(<TextFileImport onImport={onImport} draftKey="b" />);
  await act(async () => finish("stale")); expect(onImport).not.toHaveBeenCalled();
  readDraftText.mockResolvedValue("0xabc,0.1\n");
  await waitFor(() => expect(screen.getByRole("button", { name: /读取到草稿/ })).not.toHaveClass("ant-btn-loading"));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: /读取到草稿/ })));
  expect(onImport).toHaveBeenCalledWith("0xabc,0.1\n");
});


it("opens the native chooser and imports the selected file, preserving cancellation", async () => {
  const onImport = vi.fn(); chooseTextFile.mockResolvedValueOnce(null).mockResolvedValueOnce("/tmp/chosen.csv");
  readDraftText.mockResolvedValue("0xabc\n0xdef");
  render(<TextFileImport onImport={onImport} />);
  await act(async () => fireEvent.click(screen.getByRole("button", { name: /导入 CSV \/ TXT/ })));
  expect(readDraftText).not.toHaveBeenCalled(); expect(onImport).not.toHaveBeenCalled();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: /导入 CSV \/ TXT/ })));
  expect(readDraftText).toHaveBeenCalledExactlyOnceWith("/tmp/chosen.csv");
  expect(onImport).toHaveBeenCalledExactlyOnceWith("0xabc\n0xdef");
  expect(screen.getByText("/tmp/chosen.csv")).toBeInTheDocument();
});

it("does not read a file selected after the import context changed", async () => {
  let choose; chooseTextFile.mockImplementation(() => new Promise(resolve => { choose = resolve; }));
  const onImport = vi.fn(); const view = render(<TextFileImport onImport={onImport} draftKey="before" />);
  fireEvent.click(screen.getByRole("button", { name: /导入 CSV \/ TXT/ }));
  view.rerender(<TextFileImport onImport={onImport} draftKey="after" />);
  await act(async () => choose("/tmp/late.csv"));
  expect(readDraftText).not.toHaveBeenCalled(); expect(onImport).not.toHaveBeenCalled();
});
