import { setTheme as setAppTheme } from "@tauri-apps/api/app";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

async function applyNativeTheme(theme) {
  if (!isTauri()) return;
  // Windows needs the window setting for decorations; Linux/macOS apply
  // this preference app-wide. Await both before applying a newer preference.
  const outcomes = await Promise.allSettled([
    Promise.resolve().then(() => setAppTheme(theme)),
    Promise.resolve().then(() => getCurrentWindow().setTheme(theme)),
  ]);
  if (outcomes.some((outcome) => outcome.status === "rejected")) {
    const error = new Error("The native window theme could not be synchronized.");
    error.code = "native_theme_unavailable";
    throw error;
  }
}

// One in-flight update and one latest preference, independent of the number
// of clicks. A failed preference is retried only after another explicit call.
export function createNativeThemeSync(apply = applyNativeTheme) {
  let requested;
  let running;
  return (theme) => {
    requested = theme === "dark" ? "dark" : "light";
    if (!running) {
      running = Promise.resolve().then(async () => {
        try {
          while (requested != null) {
            const next = requested;
            requested = null;
            try {
              await apply(next);
            } catch (error) {
              if (requested == null) throw error;
            }
          }
        } finally { running = null; }
      });
    }
    return running;
  };
}
