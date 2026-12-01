import { open } from "@tauri-apps/plugin-dialog";

export function chooseAbiDirectory(defaultPath) {
  return open({ directory: true, multiple: false, ...(defaultPath ? { defaultPath } : {}) });
}
export function chooseAbiFile(defaultPath) {
  return open({ multiple: false, filters: [{ name: "ABI / Artifact", extensions: ["json"] }], ...(defaultPath ? { defaultPath } : {}) });
}
export function chooseTextFile(defaultPath) {
  return open({ multiple: false, filters: [{ name: "CSV / TXT", extensions: ["csv", "txt"] }], ...(defaultPath ? { defaultPath } : {}) });
}
