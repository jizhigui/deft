import { defineConfig } from "vite";
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022", rollupOptions: { input: ["index.html", "region.html", "hud.html", "float.html", "edit.html", "settings.html"] } },
});
