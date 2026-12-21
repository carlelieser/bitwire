import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { createLeftOver, type LeftOver, leftOverText } from "./leftOver";

const FOUND: LeftOver = { found: "/home/me/.local/share/bitwire/config.toml", readFrom: "/home/me/.config/bitwire/config.toml" };
const settle = () => new Promise((done) => setTimeout(done));

function storage(initial?: string) {
  const values = new Map<string, string>(initial === undefined ? [] : [["left-over-config-dismissed", initial]]);
  return { getItem: (key: string) => values.get(key) ?? null, setItem: (key: string, value: string) => void values.set(key, value) };
}

function subject(found: LeftOver | null, saved = storage()) {
  return { saved, left: createRoot(() => createLeftOver({ leftOverSettings: () => Promise.resolve(found) }, saved)) };
}

describe("a config.toml the engine no longer reads", () => {
  it("is shown with both places until it is dismissed", async () => {
    const { left } = subject(FOUND);
    await settle();

    expect(left.notice()).toEqual(FOUND);
    expect(leftOverText(FOUND)).toContain(FOUND.found);
    expect(leftOverText(FOUND)).toContain(FOUND.readFrom);
  });

  it("is not shown when the shell found none", async () => {
    const { left } = subject(null);
    await settle();

    expect(left.notice()).toBeUndefined();
  });

  it("stays dismissed for good, also in the next window", async () => {
    const first = subject(FOUND);
    await settle();

    first.left.dismiss();

    expect(first.left.notice()).toBeUndefined();
    const next = subject(FOUND, first.saved);
    await settle();
    expect(next.left.notice()).toBeUndefined();
  });
});
