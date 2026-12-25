import { afterEach, describe, expect, it, vi } from "vitest";

import { followHeldWhileShown } from "./heldWhileShown";

function become(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  document.dispatchEvent(new Event("visibilitychange"));
}

/** A shell holding `held`, which hands it out once, and can tell that more waits. */
function shell(held: string[]) {
  let waiting = [...held];
  let tell: (() => void) | undefined;
  const take = vi.fn(async () => waiting.splice(0));
  return {
    take,
    hold: (items: string[]) => ((waiting = [...waiting, ...items]), tell?.()),
    source: { listen: (heard: () => void) => ((tell = heard), () => (tell = undefined)), take },
  };
}

/** The take's answer and its `then` are two turns of the microtask queue. */
async function settled() {
  for (let turn = 0; turn < 3; turn += 1) {
    await Promise.resolve();
  }
}

afterEach(() => vi.restoreAllMocks());

describe("what the shell holds for a window to tell", () => {
  it("is taken nowhere while the window is hidden, and told once it is shown", async () => {
    become("hidden");
    const held = shell(["links.txt"]);
    const shown: string[][] = [];

    followHeldWhileShown(held.source, (items) => shown.push(items));
    held.hold(["notes.iso"]);
    await settled();
    expect([held.take.mock.calls.length, shown]).toEqual([0, []]);

    become("visible");
    await settled();
    expect(shown).toEqual([["links.txt", "notes.iso"]]);
  });

  it("is taken as a shown window starts and each time the shell tells, until stopped", async () => {
    become("visible");
    const held = shell(["links.txt"]);
    const shown: string[][] = [];

    const stop = followHeldWhileShown(held.source, (items) => shown.push(items));
    await settled();
    held.hold(["notes.iso"]);
    await settled();
    stop();
    held.hold(["later.txt"]);
    become("visible");
    await settled();

    expect(shown).toEqual([["links.txt"], ["notes.iso"]]);
  });
});
