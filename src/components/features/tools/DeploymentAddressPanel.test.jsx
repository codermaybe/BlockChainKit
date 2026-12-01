import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import DeploymentAddressPanel from "./DeploymentAddressPanel.jsx";
import { predictDeploymentAddress } from "../../../native/scratchpad.js";
vi.mock("../../../native/scratchpad.js", () => ({ predictDeploymentAddress: vi.fn() }));
vi.mock("../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
const reply = { scheme: "CREATE2", address: "0x" + "12".repeat(20), deployer: "0x" + "34".repeat(20), salt: "0x" + "00".repeat(32), init_code_hash: "0x" + "ab".repeat(32), formula: "CREATE2" };
beforeEach(() => { vi.resetAllMocks(); predictDeploymentAddress.mockResolvedValue(reply); });
it("keeps init code and hash modes explicit and invalidates the previous prediction", async () => {
  render(<DeploymentAddressPanel />);
  fireEvent.click(screen.getByText("CREATE2", { selector: ".ant-segmented-item-label" }));
  fireEvent.change(screen.getByLabelText("Deployer"), { target: { value: reply.deployer } });
  fireEvent.change(screen.getByLabelText("CREATE2 salt"), { target: { value: reply.salt } });
  fireEvent.click(screen.getByText("Init code hash", { selector: ".ant-segmented-item-label" }));
  fireEvent.change(screen.getByLabelText("Init code or hash"), { target: { value: reply.init_code_hash } });
  fireEvent.keyDown(screen.getByLabelText("Init code or hash"), { key: "Enter", ctrlKey: true });
  await screen.findByText(reply.address);
  expect(predictDeploymentAddress).toHaveBeenCalledWith({ kind: "create2", deployer: reply.deployer, salt: reply.salt, init_code: { kind: "hash", value: reply.init_code_hash } }, expect.anything());
  fireEvent.change(screen.getByLabelText("CREATE2 salt"), { target: { value: "0x" } });
  expect(screen.queryByText(reply.address)).toBeNull();
});
it("does not restore an old address after hiding the panel", async () => {
  let resolve; predictDeploymentAddress.mockReturnValue(new Promise(done => { resolve = done; }));
  const view = render(<DeploymentAddressPanel />);
  fireEvent.click(screen.getByRole("button", { name: "预测部署地址" }));
  view.rerender(<DeploymentAddressPanel active={false} />);
  await act(async () => resolve(reply));
  expect(screen.queryByText(reply.address)).toBeNull();
});

it.each([{}, { ctrlKey: true }, { metaKey: true }])("predicts from Enter %j in a parameter field and ignores IME composition", async modifiers => {
  render(<DeploymentAddressPanel />);
  fireEvent.change(screen.getByLabelText("Deployer"), { target: { value: reply.deployer } });
  const input = screen.getByLabelText("Deployment nonce");
  fireEvent.change(input, { target: { value: "9" } });
  fireEvent.keyDown(input, { key: "Enter", isComposing: true, ...modifiers });
  fireEvent.keyDown(input, { key: "Enter", keyCode: 229, ...modifiers });
  expect(predictDeploymentAddress).not.toHaveBeenCalled();
  fireEvent.keyDown(input, { key: "Enter", ...modifiers });
  await screen.findByText(reply.address);
  expect(predictDeploymentAddress).toHaveBeenCalledExactlyOnceWith({ kind: "create", deployer: reply.deployer, nonce: "9" }, expect.anything());
});
