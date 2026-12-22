import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";
import solid from "vite-plugin-solid";

import { tokenCss } from "./src/design/css.ts";

const TOKENS = "virtual:bitwire-tokens.css";

/** Serves the design tokens as a stylesheet generated at build time. */
function tokens(): Plugin {
  return {
    name: "bitwire-tokens",
    resolveId: (id) => (id === TOKENS ? `\0${TOKENS}` : undefined),
    load: (id) => (id === `\0${TOKENS}` ? tokenCss() : undefined),
  };
}

export default defineConfig({
  plugins: [solid(), tokens()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022" },
  test: {
    // Pure tests stay in node; only `*.dom.test.tsx` pays for a DOM.
    // A stylesheet a test reads as text keeps its content.
    css: { include: [/\?raw/] },
    projects: [
      { extends: true, test: { name: "node", environment: "node", include: ["src/**/*.test.ts"] } },
      { extends: true, test: { name: "dom", environment: "jsdom", include: ["src/**/*.dom.test.tsx"], setupFiles: ["./src/testing/dom.ts"] } },
    ],
  },
});
