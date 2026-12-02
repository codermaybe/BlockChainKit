export { isTauri as isNativeRuntimeAvailable } from "@tauri-apps/api/core";

export function nativeRuntimeRequiredMessage(locale = globalThis.document?.documentElement?.lang || globalThis.navigator?.language || "en") {
  return locale.toLowerCase().startsWith("zh")
    ? "此功能需要 BlockchainKit 桌面应用的 Native 运行时。请在桌面应用中操作；浏览器预览不支持 Native 功能。"
    : "This feature requires the BlockchainKit desktop app's Native runtime. Open the desktop app; Native features are unavailable in browser previews.";
}
