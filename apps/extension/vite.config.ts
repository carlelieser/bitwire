import { readFileSync } from "node:fs";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";

import { buildManifest, parseIds, type Browser, type Manifest } from "./build/manifest.ts";

function readText(file: string): string {
  return readFileSync(new URL(file, import.meta.url), "utf8");
}

function readManifest(file: string): Manifest {
  return JSON.parse(readText(file)) as Manifest;
}

/** Writes the browser's `manifest.json` beside the bundle. */
function manifest(browser: Browser): Plugin {
  return {
    name: "bitwire-manifest",
    generateBundle() {
      const built = buildManifest(
        {
          base: readManifest("./manifest.base.json"),
          overlay: readManifest(`./manifest.${browser}.json`),
          ids: parseIds(readText("./extension-ids.toml")),
          packageVersion: (JSON.parse(readText("./package.json")) as { version: string }).version,
        },
        browser,
      );
      this.emitFile({ type: "asset", fileName: "manifest.json", source: `${JSON.stringify(built, null, 2)}\n` });
    },
  };
}

export default defineConfig(({ mode }) => {
  const browser: Browser = mode === "firefox" ? "firefox" : "chromium";
  return {
    plugins: [manifest(browser)],
    clearScreen: false,
    build: {
      target: "es2022",
      outDir: `dist/${browser}`,
      emptyOutDir: true,
      rollupOptions: {
        input: { background: "src/background/main.ts" },
        output: { entryFileNames: "[name].js", format: "iife" },
      },
    },
    test: {
      environment: "node",
      include: ["src/**/*.test.ts", "build/**/*.test.ts"],
    },
  };
});
