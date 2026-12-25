import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";
import solid from "vite-plugin-solid";

import { tokenCss } from "./src/design/css.ts";
import { filesHolding } from "./src/preview/guard.ts";
import { PREVIEW_ONLY_MARKER } from "./src/preview/marker.ts";
import { CATALOGUE_MODULE, catalogueModule, filesWithTestLocales } from "./src/i18n/catalogueModule.ts";

const TOKENS = "virtual:bitwire-tokens.css";
const ENGLISH = fileURLToPath(new URL("../../locales/en-US/", import.meta.url));

/** Serves the design tokens as a stylesheet generated at build time. */
function tokens(): Plugin {
  return {
    name: "bitwire-tokens",
    resolveId: (id) => (id === TOKENS ? `\0${TOKENS}` : undefined),
    load: (id) => (id === `\0${TOKENS}` ? tokenCss() : undefined),
  };
}

/** Serves the catalogue from `locales/`; the test locales only off a release build, which fails if one reaches it. */
function catalogue(): Plugin {
  let isRelease = false;
  return {
    name: "bitwire-catalogue",
    configResolved: (config) => void (isRelease = config.command === "build"),
    resolveId: (id) => (id === CATALOGUE_MODULE ? `\0${CATALOGUE_MODULE}` : undefined),
    load(id) {
      if (id !== `\0${CATALOGUE_MODULE}`) return undefined;
      const files = readdirSync(ENGLISH).filter((name) => name.endsWith(".ftl")).sort().map((name) => `${ENGLISH}${name}`);
      files.forEach((file) => this.addWatchFile(file));
      return catalogueModule(files.map((file) => readFileSync(file, "utf8")), !isRelease);
    },
    generateBundle(_, bundle) {
      const leaked = filesWithTestLocales(Object.fromEntries(Object.values(bundle).map((file) => [file.fileName, file.type === "chunk" ? file.code : String(file.source)])));
      if (leaked.length > 0) this.error(`A test locale reached the release build in ${leaked.join(", ")}`);
    },
  };
}

/** Fails a release build that holds the preview, which the literal check leaves out for being dev-only. */
function previewLeftOut(): Plugin {
  return {
    name: "bitwire-preview-left-out",
    generateBundle(_, bundle) {
      const held = filesHolding(Object.fromEntries(Object.values(bundle).map((file) => [file.fileName, file.type === "chunk" ? file.code : String(file.source)])), PREVIEW_ONLY_MARKER);
      if (held.length > 0) this.error(`The preview reached the release build in ${held.join(", ")}`);
    },
  };
}

export default defineConfig({
  plugins: [solid(), tokens(), catalogue(), previewLeftOut()],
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
