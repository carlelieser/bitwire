import type { Plugin } from "vite";
import { describe, expect, it } from "vitest";

import config from "../../vite.config";
import { CATALOGUE_MODULE } from "./catalogueModule";

type Hook = (this: unknown, ...args: unknown[]) => unknown;

function catalogue(): Record<string, Hook> {
  const plugin = (config.plugins ?? []).flat().find((candidate): candidate is Plugin => (candidate as Plugin | null)?.name === "bitwire-catalogue");
  if (plugin === undefined) {
    throw new Error("vite.config.ts has no bitwire-catalogue plugin");
  }
  return plugin as unknown as Record<string, Hook>;
}

/** The catalogue module's locales, as `command` would load it. */
function loadedLocales(command: "build" | "serve"): string[] {
  const plugin = catalogue();
  plugin["configResolved"]?.call(undefined, { command });
  const code = plugin["load"]?.call({ addWatchFile: () => undefined }, `\0${CATALOGUE_MODULE}`) as string;
  return Object.keys(JSON.parse(code.slice("export default ".length, -";\n".length)) as object);
}

describe("the catalogue plugin", () => {
  it("serves the test locales to the dev server and the tests, and leaves them out of a release build", () => {
    expect(loadedLocales("serve")).toEqual(["en-US", "en-XA", "ar-XB"]);
    expect(loadedLocales("build")).toEqual(["en-US"]);
  });

  it("fails a release build whose output holds a test locale's text", () => {
    const plugin = catalogue();
    const context = { error: (text: string) => { throw new Error(text); } };
    const bundle = { "assets/index.js": { type: "chunk", fileName: "assets/index.js", code: "x" }, "assets/leak.js": { type: "asset", fileName: "assets/leak.js", source: "⟦Ŕéšţåŕţ⟧" } };

    expect(() => plugin["generateBundle"]?.call(context, {}, bundle)).toThrow("A test locale reached the release build in assets/leak.js");
    expect(() => plugin["generateBundle"]?.call(context, {}, { "assets/index.js": bundle["assets/index.js"] })).not.toThrow();
  });
});
