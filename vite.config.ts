import { defineConfig } from "vite";

// Tauri 要求固定端口，且失败时不能自动换端口（否则 WebView 加载不到）。
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**", "**/legacy/**"],
    },
  },
  build: {
    target: "safari15",
    rollupOptions: {
      input: {
        main: "index.html",
        settings: "settings.html",
      },
    },
  },
});
