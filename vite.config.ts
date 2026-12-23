import { defineConfig } from "vite";

// `PORT=1440` for a second one next to the first, also for `npm run browser`.
const port = Number(process.env.PORT ?? 1430);

// https://tauri.app/start/frontend/vite/
export default defineConfig({
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
    // Only used by `npm run browser`: the same back end, for working on the pages in a browser.
    proxy: { "/rpc": `http://127.0.0.1:${port + 1}` },
  },
  build: { target: "safari17.5" },
});
