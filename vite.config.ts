import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(({ mode }) => ({
  plugins: [react()],

  // Mode « demo » : les appels à Tauri sont remplacés par des données fictives (captures d'écran du README).
  resolve:
    mode === "demo"
      ? {
          alias: {
            "@tauri-apps/api/core": "/src/demo/core.ts",
            "@tauri-apps/api/event": "/src/demo/event.ts",
            "@tauri-apps/api/app": "/src/demo/app.ts",
            "@tauri-apps/plugin-opener": "/src/demo/opener.ts",
          },
        }
      : undefined,

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // Couverture : `npm run coverage`. Seuils juste sous la mesure actuelle, à relever quand elle monte, jamais l'inverse.
  test: {
    setupFiles: "src/test/setup.ts",
    // Les machines de GitHub vont du simple au triple : la limite attrape un test bloqué, pas une machine lente.
    testTimeout: 30_000,
    // Aucun appel à Tauri dans les tests : les réponses fictives de la démo.
    alias: {
      "@tauri-apps/api/core": "/src/test/tauri.ts",
      "@tauri-apps/api/event": "/src/demo/event.ts",
      "@tauri-apps/api/app": "/src/demo/app.ts",
      "@tauri-apps/plugin-opener": "/src/test/opener.ts",
    },
    exclude: ["**/node_modules/**", "**/src-tauri/**", "**/e2e/**"],
    coverage: {
      include: ["src/**/*.{ts,tsx}"],
      exclude: ["src/demo/**", "src/vite-env.d.ts", "src/main.tsx", "src/test/**", "**/*.test.*"],
      reporter: ["text"],
      thresholds: { lines: 97, statements: 95, functions: 93, branches: 91 },
    },
  },
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
