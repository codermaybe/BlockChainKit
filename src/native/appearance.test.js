import { beforeEach, expect, it, vi } from "vitest";
import { setTheme as setAppTheme } from "@tauri-apps/api/app";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { createNativeThemeSync } from "./appearance.js";

vi.mock("@tauri-apps/api/app", () => ({ setTheme: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ isTauri: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: vi.fn() }));
beforeEach(() => { vi.clearAllMocks(); isTauri.mockReturnValue(true); });

it("updates both app and window through the native boundary", async () => {
  const setWindowTheme = vi.fn().mockResolvedValue();
  getCurrentWindow.mockReturnValue({ setTheme: setWindowTheme });
  setAppTheme.mockResolvedValue();
  await createNativeThemeSync()("dark");
  expect(setAppTheme).toHaveBeenCalledWith("dark");
  expect(setWindowTheme).toHaveBeenCalledWith("dark");
});

it("keeps only the latest pending preference and cannot finish with an older theme", async () => {
  let finish;
  const applied = [];
  const apply = vi.fn(async (theme) => {
    if (theme === "light") await new Promise((resolve) => { finish = resolve; });
    applied.push(theme);
  });
  const sync = createNativeThemeSync(apply);
  const done = sync("light");
  await Promise.resolve();
  sync("dark"); sync("light"); sync("dark");
  expect(apply).toHaveBeenCalledTimes(1);
  finish(); await done;
  expect(applied).toEqual(["light", "dark"]);
});

it("waits for both native calls even if one rejects, and only retries explicitly", async () => {
  let finish;
  const setWindowTheme = vi.fn().mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; })).mockResolvedValue();
  getCurrentWindow.mockReturnValue({ setTheme: setWindowTheme });
  setAppTheme.mockRejectedValueOnce(new Error("denied")).mockResolvedValue();
  const sync = createNativeThemeSync();
  const first = sync("dark");
  const rejected = expect(first).rejects.toMatchObject({ code: "native_theme_unavailable" });
  await vi.waitFor(() => expect(setWindowTheme).toHaveBeenCalledTimes(1));
  finish(); await rejected;
  expect(setAppTheme).toHaveBeenCalledTimes(1);
  await sync("light");
  expect(setWindowTheme).toHaveBeenLastCalledWith("light");
});

it("does not call native APIs in the component test preview", async () => {
  isTauri.mockReturnValue(false);
  await createNativeThemeSync()("dark");
  expect(setAppTheme).not.toHaveBeenCalled();
  expect(getCurrentWindow).not.toHaveBeenCalled();
});

it("continues with the latest preference after an obsolete update fails", async () => {
  let fail;
  const apply = vi.fn().mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; })).mockResolvedValue();
  const sync = createNativeThemeSync(apply);
  const done = sync("dark");
  await Promise.resolve();
  sync("light");
  fail(new Error("obsolete failure"));
  await expect(done).resolves.toBeUndefined();
  expect(apply).toHaveBeenLastCalledWith("light");
});
