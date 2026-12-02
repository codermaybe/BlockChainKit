// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import fixture from "../../fixtures/ipc/artifact-page.json";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
  invoke.mockImplementation(async (command) => command === "handshake"
    ? { protocol: 16, core: "blockchainkit-native-core", capabilities: ["managed-artifact-read"] }
    : fixture.page);
});

it("sends operation-scoped byte cursors and returns the shared Unicode fixture", async () => {
  const { getArtifactPage } = await import("./client.js");
  const { operation_id: operationId, artifact_id: artifactId, offset, limit } = fixture.request;
  expect(await getArtifactPage(operationId, artifactId, { offset, limit })).toEqual(fixture.page);
  expect(invoke).toHaveBeenLastCalledWith("get_artifact_page", { request: fixture.request });
  await getArtifactPage(operationId, artifactId, { offset: fixture.page.next_offset });
  expect(invoke).toHaveBeenLastCalledWith("get_artifact_page", {
    request: { operation_id: operationId, artifact_id: artifactId, offset: 4, limit: 16384 },
  });
});

it("preserves structured integrity failures for a persistent UI error", async () => {
  const { getArtifactPage } = await import("./client.js");
  invoke.mockImplementation(async (command) => {
    if (command === "handshake") return { protocol: 16, core: "blockchainkit-native-core", capabilities: ["managed-artifact-read"] };
    throw { code: "storage", message: "persistence layer failed", detail: { kind: "corrupt" }, sources: [{ origin: "storage", text: "artifact 1 integrity hash mismatch" }] };
  });
  await expect(getArtifactPage(1, 1)).rejects.toMatchObject({
    code: "storage", detail: { kind: "corrupt" }, sources: [{ origin: "storage", text: "artifact 1 integrity hash mismatch" }],
  });
});

it("rejects a core without the capability before asking for artifact bytes", async () => {
  const { getArtifactPage } = await import("./client.js");
  invoke.mockResolvedValue({ protocol: 16, core: "blockchainkit-native-core", capabilities: [] });
  await expect(getArtifactPage(1, 1)).rejects.toMatchObject({ code: "unsupported" });
  expect(invoke).toHaveBeenCalledTimes(1);
  expect(invoke).toHaveBeenCalledWith("handshake");
});
