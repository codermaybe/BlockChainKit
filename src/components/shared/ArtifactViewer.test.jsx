import { useLayoutEffect } from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { getArtifactPage } from "../../native/client.js";
import ArtifactViewer from "./ArtifactViewer.jsx";

vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ getArtifactPage: vi.fn() }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, disabled }) => <button disabled={disabled} onClick={onClick}>{children}</button>,
}));
const artifact = { id: 3, sha256: "digest", size: 9, kind: "rpc-response" };
const first = { operation_id: 7, artifact, offset: 0, next_offset: 4, encoding: "utf8", content: "a中" };
beforeEach(() => vi.resetAllMocks());

it("accepts an evidence request as soon as the viewer commits", async () => {
  getArtifactPage.mockResolvedValue(first);
  function OpenOnCommit() {
    // A parent layout effect deterministically reaches the public button
    // after its DOM exists but before the viewer's passive effects run.
    useLayoutEffect(() => { screen.getByRole("button", { name: "查看完整证据 #3" }).click(); }, []);
    return <ArtifactViewer operationId={7} artifact={artifact} />;
  }
  await act(async () => { render(<OpenOnCommit />); });
  expect(getArtifactPage).toHaveBeenCalledExactlyOnceWith(7, 3, { offset: 0, limit: 16384 });
  expect(screen.getByLabelText("证据内容")).toHaveTextContent("a中");
});

it("reads only on request and uses Native byte cursors to move both ways", async () => {
  getArtifactPage.mockResolvedValueOnce(first)
    .mockResolvedValueOnce({ ...first, offset: 4, next_offset: null, content: "🙂z" })
    .mockResolvedValueOnce(first);
  render(<ArtifactViewer operationId={7} artifact={artifact} />);
  expect(getArtifactPage).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "查看完整证据 #3" }));
  await screen.findByText("a中");
  expect(screen.getByRole("button", { name: "上一页" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "下一页" }));
  await screen.findByText("🙂z");
  expect(getArtifactPage).toHaveBeenLastCalledWith(7, 3, { offset: 4, limit: 16384 });
  expect(screen.getByRole("button", { name: "下一页" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "上一页" }));
  await screen.findByText("a中");
  expect(getArtifactPage).toHaveBeenLastCalledWith(7, 3, { offset: 0, limit: 16384 });
});

it("shows integrity failures persistently and retries only after another click", async () => {
  getArtifactPage.mockRejectedValueOnce(new Error("Artifact integrity check failed"))
    .mockResolvedValueOnce({ ...first, next_offset: null, encoding: "hex", content: "00ff" });
  render(<ArtifactViewer operationId={7} artifact={artifact} />);
  fireEvent.click(screen.getByRole("button", { name: "查看完整证据 #3" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Artifact integrity check failed");
  expect(getArtifactPage).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByRole("button", { name: "重新读取" }));
  await screen.findByText("00ff");
  expect(screen.getByText(/二进制 · 十六进制/)).toBeInTheDocument();
});

it("rejects a late page after closing and reopening the viewer", async () => {
  let finish;
  getArtifactPage.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }))
    .mockResolvedValueOnce({ ...first, content: "current evidence" });
  render(<ArtifactViewer operationId={7} artifact={artifact} />);
  fireEvent.click(screen.getByRole("button", { name: "查看完整证据 #3" }));
  fireEvent.click(screen.getByRole("button", { name: "收起证据 #3" }));
  fireEvent.click(screen.getByRole("button", { name: "查看完整证据 #3" }));
  await screen.findByText("current evidence");
  await act(async () => finish(first));
  expect(screen.queryByText("a中")).not.toBeInTheDocument();
  expect(screen.getByText("current evidence")).toBeInTheDocument();
});

it("discards pending evidence when the task center becomes inactive", async () => {
  let finish;
  getArtifactPage.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const view = render(<ArtifactViewer operationId={7} artifact={artifact} />);
  fireEvent.click(screen.getByRole("button", { name: "查看完整证据 #3" }));
  view.rerender(<ArtifactViewer operationId={7} artifact={artifact} active={false} />);
  await act(async () => finish(first));
  expect(screen.queryByText("a中")).not.toBeInTheDocument();
  view.rerender(<ArtifactViewer operationId={7} artifact={artifact} />);
  expect(getArtifactPage).toHaveBeenCalledTimes(1);
});

it("does not display a response belonging to a different task", async () => {
  getArtifactPage.mockResolvedValue({ ...first, operation_id: 9 });
  render(<ArtifactViewer operationId={7} artifact={artifact} />);
  fireEvent.click(screen.getByRole("button", { name: "查看完整证据 #3" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("返回的证据与所选任务不一致");
  expect(screen.queryByText("a中")).not.toBeInTheDocument();
});
