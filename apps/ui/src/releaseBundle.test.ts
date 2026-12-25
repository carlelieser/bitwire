import { fileURLToPath } from "node:url";

import { build } from "vite";
import { describe, expect, it } from "vitest";

import { PREVIEW_ONLY_MARKER } from "./preview/engine";

/** The release build, in memory: the config's own, with nothing written. */
async function releaseOutput(): Promise<string[]> {
  const result = await build({ configFile: fileURLToPath(new URL("../vite.config.ts", import.meta.url)), logLevel: "silent", build: { write: false } });
  const outputs = Array.isArray(result) ? result : [result];
  return outputs.flatMap((output) => ("output" in output ? output.output : [])).map((file) => (file.type === "chunk" ? file.code : String(file.source)));
}

describe("the release build", () => {
  it("holds nothing from the preview, whose fake engine text the literal check leaves out", async () => {
    const files = await releaseOutput();

    expect(files.length).toBeGreaterThan(0);
    expect(files.filter((text) => text.includes(PREVIEW_ONLY_MARKER))).toEqual([]);
  }, 60_000);
});
