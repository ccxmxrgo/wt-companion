import { resolve } from "node:path";
import { defineConfig } from "vite";

// During `npm run dev`, API calls go to a running wt-companion-server.
export default defineConfig({
  build: {
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        index: resolve(__dirname, "index.html"),
        overlay: resolve(__dirname, "overlay.html"),
        map: resolve(__dirname, "map.html"),
        gauges: resolve(__dirname, "gauges.html"),
      },
    },
  },
  server: {
    proxy: {
      "/api": "http://127.0.0.1:8112",
      "/map.img": "http://127.0.0.1:8112",
    },
  },
});
