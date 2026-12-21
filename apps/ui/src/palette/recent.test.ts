import { describe, expect, it } from "vitest";

import { loadRecent, RECENT_COUNT, remember } from "./recent";

function memory(initial?: string) {
  const values = new Map<string, string>(initial === undefined ? [] : [["palette-recent", initial]]);
  return { getItem: (key: string) => values.get(key) ?? null, setItem: (key: string, value: string) => void values.set(key, value) };
}

describe("recent commands", () => {
  it("start empty, and stay empty when what was stored means nothing", () => {
    expect(loadRecent(memory())).toEqual([]);
    expect(loadRecent(memory("not json"))).toEqual([]);
    expect(loadRecent(memory('{"a":1}'))).toEqual([]);
  });

  it("put the newest first and list one command once", () => {
    const storage = memory();

    remember(storage, "add");
    remember(storage, "pause-all");
    remember(storage, "add");

    expect(loadRecent(storage)).toEqual(["add", "pause-all"]);
  });

  it("keep only the last five", () => {
    const storage = memory();

    for (let index = 0; index < RECENT_COUNT + 2; index += 1) {
      remember(storage, `command-${index}`);
    }

    expect(loadRecent(storage)).toEqual(["command-6", "command-5", "command-4", "command-3", "command-2"]);
  });
});
