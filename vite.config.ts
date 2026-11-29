import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [vue()],
  // Keep Rust errors visible.
  clearScreen: false,
  // Tauri expects a fixed port.
  server: {
    port: 1460,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1461 } : undefined,
    watch: {
      ignored: ["**/src-tauri/**", "**/mtp-core/**", "**/target/**"],
    },
  },
}));
