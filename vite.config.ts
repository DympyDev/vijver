import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { resolve } from "node:path";

// One HTML entry per window type. Tauri loads them as `windows/<name>/index.html`.
const windows = ["sidebar", "popup", "launcher", "toast", "osd", "settings"];

export default defineConfig({
  root: "src",
  plugins: [svelte()],
  clearScreen: false,
  resolve: {
    alias: { $lib: resolve(import.meta.dirname, "src/lib") },
  },
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "chrome120",
    rollupOptions: {
      input: Object.fromEntries(windows.map((w) => [w, resolve(import.meta.dirname, `src/windows/${w}/index.html`)])),
    },
  },
});
