import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium, expect, test } from "@playwright/test";

import { parseIds } from "../build/manifest.ts";

interface PageGlobals {
  chrome: { runtime: { getManifest(): { manifest_version: number; name: string } } };
}

const build = join(import.meta.dirname, "..", "dist", "chromium");
const { chromium: chromiumIds } = parseIds(readFileSync(join(import.meta.dirname, "..", "extension-ids.toml"), "utf8"));

test("the service worker starts and the manifest loads", async () => {
  const profile = mkdtempSync(join(tmpdir(), "bitwire-extension-"));
  const context = await chromium.launchPersistentContext(profile, {
    channel: "chromium",
    args: [`--disable-extensions-except=${build}`, `--load-extension=${build}`],
  });
  try {
    const worker = context.serviceWorkers()[0] ?? (await context.waitForEvent("serviceworker"));
    expect(worker.url()).toBe(`chrome-extension://${chromiumIds.dev}/background.js`);
    const manifest = await worker.evaluate(() => (globalThis as unknown as PageGlobals).chrome.runtime.getManifest());
    expect(manifest.manifest_version).toBe(3);
    expect(manifest.name).toBe("Bitwire");
  } finally {
    await context.close();
    rmSync(profile, { recursive: true, force: true });
  }
});
