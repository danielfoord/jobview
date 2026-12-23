import { defineConfig } from "vite";

// https://tauri.app/start/frontend/vite/
export default defineConfig({
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1430,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
    // Only used by `npm run browser`: the same back end, for working on the pages in a browser.
    proxy: { "/rpc": "http://127.0.0.1:1431" },
  },
  build: { target: "safari17.5" },
});
