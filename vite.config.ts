import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Keep dev server on 9754 to match Tauri config

export default defineConfig(() => {
  return {
    // Runtime public settings and Native credentials never come from build env.
    envDir: false,
    envPrefix: [],
    plugins: [react()],
    optimizeDeps: {
      // Scan the real browser entry, not Rust build artifacts under target/.
      entries: ["index.html"],
    },
    server: {
      port: 9754,
      strictPort: true,
      host: true,
      watch: {
        // Native build outputs are not frontend sources and can contain many files.
        ignored: ["**/target/**"],
      },
    },
    preview: {
      port: 9754,
      strictPort: true,
      host: true,
    },
    build: {
      outDir: "dist",
    },
    test: {
      environment: "jsdom",
      globals: true,
      setupFiles: ["./src/test/setup.js"],
      coverage: {
        provider: "v8",
      },
    },
  };
});
