import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Configuration prévue pour Tauri : port fixe (devUrl dans tauri.conf.json),
// et Vite ne surveille pas src-tauri (cargo s'en charge).
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "localhost",
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    sourcemap: false,
  },
});
