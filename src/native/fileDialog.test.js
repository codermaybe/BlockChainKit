// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { open } from "@tauri-apps/plugin-dialog";
import { chooseAbiDirectory, chooseAbiFile, chooseTextFile } from "./fileDialog.js";
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
beforeEach(() => vi.clearAllMocks());
it("opens native directory and filtered file dialogs and preserves cancellation", async () => {
  open.mockResolvedValue(null);
  expect(await chooseAbiDirectory("/work/contracts")).toBeNull();
  expect(open).toHaveBeenLastCalledWith({ directory: true, multiple: false, defaultPath: "/work/contracts" });
  await chooseAbiFile();
  expect(open).toHaveBeenLastCalledWith({ multiple: false, filters: [{ name: "ABI / Artifact", extensions: ["json"] }] });
  await chooseTextFile();
  expect(open).toHaveBeenLastCalledWith({ multiple: false, filters: [{ name: "CSV / TXT", extensions: ["csv", "txt"] }] });
});
