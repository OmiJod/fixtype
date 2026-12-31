import { defineConfig } from "vitest/config";

export default defineConfig({
  root: "ui",
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: "127.0.0.1" },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    rollupOptions: { input: ["ui/popup.html", "ui/notice.html", "ui/settings.html"] },
  },
  test: { environment: "jsdom" },
});
