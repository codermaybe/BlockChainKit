import React from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import PublicRpcEditor from "./PublicRpcEditor.jsx";
import { getConnectionStatus } from "../../native/client.js";
vi.mock("../../native/client.js", () => ({ getConnectionStatus: vi.fn() }));
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("antd", () => {
  const Space = ({ children }) => <div>{children}</div>; Space.Compact = Space;
  return { Space, Alert: ({ title }) => <div role="alert">{title}</div>, Input: ({ value, onChange }) => <input aria-label="RPC" value={value} onChange={onChange} />, Button: ({ children, onClick, disabled }) => <button disabled={disabled} onClick={onClick}>{children}</button> };
});
beforeEach(() => vi.resetAllMocks());
it("keeps URL edits local until Native validates the complete public profile", async () => {
  const onSave = vi.fn();
  getConnectionStatus.mockResolvedValue({ profile: { endpoint: "https://rpc.example/{credential}" } });
  render(<PublicRpcEditor value="https://rpc.example" onSave={onSave} />);
  fireEvent.change(screen.getByLabelText("RPC"), { target: { value: "https://rpc.example/{credential}" } });
  expect(onSave).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("保存"));
  await waitFor(() => expect(onSave).toHaveBeenCalledWith("https://rpc.example/{credential}"));
});
it("rejects and clears inline authentication before ordinary IPC or shared settings receive it", async () => {
  const onSave = vi.fn();
  render(<PublicRpcEditor value="https://rpc.example" onSave={onSave} />);
  fireEvent.change(screen.getByLabelText("RPC"), { target: { value: "https://rpc.example?apikey=session-draft-secret" } });
  fireEvent.click(screen.getByText("保存"));
  await screen.findByRole("alert");
  expect(screen.getByLabelText("RPC").value).toBe("");
  expect(getConnectionStatus).not.toHaveBeenCalled();
  expect(onSave).not.toHaveBeenCalled();
});
it("preserves Native validation failures without saving an invalid profile", async () => {
  const onSave = vi.fn();
  getConnectionStatus.mockRejectedValue(new Error("Invalid public endpoint"));
  render(<PublicRpcEditor value="partial public input" onSave={onSave} />);
  fireEvent.click(screen.getByText("保存"));
  await screen.findByText("Invalid public endpoint");
  expect(onSave).not.toHaveBeenCalled();
});
