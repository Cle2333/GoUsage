import { defineConfig } from "vite";

// Tauri 要求固定端口，且失败时不能自动换端口（否则 WebView 加载不到）。
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // 同时监听 IPv4/IPv6：本机 macOS 上 vite 默认只绑 [::1]，
    // WebView 解析 localhost 到 127.0.0.1 时会连不上。
    host: "127.0.0.1",
    watch: {
      ignored: ["**/src-tauri/**"],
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
