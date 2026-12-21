import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [svelte()],
  build: { target: "es2023", modulePreload: { polyfill: false } },
  server: {
    // The server compares Origin with Host, so the original Host must reach it.
    proxy: { "/api": { target: "http://127.0.0.1:8432", changeOrigin: false } },
  },
  test: { include: ["src/**/*.test.ts"] },
});
