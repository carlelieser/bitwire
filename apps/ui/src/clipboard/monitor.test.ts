import { describe, expect, it } from "vitest";

import { createManualClock } from "./manualClock";
import { POLL_MS, startClipboardMonitor } from "./monitor";
import { createOfferLedger } from "./offers";
import type { CopiedLink } from "./links";
import type { ClipboardAccess, ClipboardRead, Pasteboard } from "./pasteboard";

/** A clipboard whose count moves when the test copies, and which counts every look. */
function fakePasteboard(access: ClipboardAccess = "allowed") {
  const state = { count: 1, text: "", reads: 0, counts: 0, failure: undefined as Error | undefined, readFailure: undefined as Error | undefined };
  const pasteboard: Pasteboard = {
    access: async () => access,
    changeCount: async () => {
      state.counts += 1;
      if (state.failure !== undefined) {
        throw state.failure;
      }
      return state.count;
    },
    read: async (): Promise<ClipboardRead> => {
      state.reads += 1;
      if (state.readFailure !== undefined) {
        throw state.readFailure;
      }
      return { kind: "text", text: state.text };
    },
  };
  return { state, pasteboard, copy: (text: string) => Object.assign(state, { count: state.count + 1, text }) };
}

function setup(over: { access?: ClipboardAccess; jobs?: string[] } = {}) {
  const clock = createManualClock();
  const board = fakePasteboard(over.access);
  const settings = { isEnabled: true, isFocused: true, extensions: ["iso"] };
  const offers: CopiedLink[][] = [];
  const failures: unknown[] = [];
  const stop = startClipboardMonitor({
    pasteboard: board.pasteboard,
    clock,
    isEnabled: () => settings.isEnabled,
    extensions: () => settings.extensions,
    isFocused: () => settings.isFocused,
    checks: { ledger: createOfferLedger(clock.now), isJob: (url) => (over.jobs ?? []).includes(url) },
    offer: (links) => offers.push(links),
    onFailure: (error) => failures.push(error),
  });
  return { clock, board, settings, offers, failures, stop, tick: () => clock.advance(POLL_MS) };
}

const LINK = "https://x.example/file.iso";

describe("the clipboard monitor", () => {
  it("offers a link copied while it watches", async () => {
    const { board, offers, tick } = setup();
    await tick();

    board.copy(LINK);
    await tick();

    expect(offers.map((links) => links.map((link) => link.url))).toEqual([[LINK]]);
  });

  it("never looks at the clipboard while the setting is off", async () => {
    const { board, settings, clock, tick } = setup();
    settings.isEnabled = false;

    board.copy(LINK);
    await clock.advance(POLL_MS * 20);
    await tick();

    expect(board.state.counts).toBe(0);
    expect(board.state.reads).toBe(0);
  });

  it("does not offer what was copied before the setting went on", async () => {
    const { board, settings, offers, tick } = setup();
    settings.isEnabled = false;
    board.copy(LINK);
    await tick();

    settings.isEnabled = true;
    await tick();
    await tick();

    expect(offers).toEqual([]);
    expect(board.state.reads).toBe(0);
  });

  it("reads only when the change count has moved", async () => {
    const { board, tick } = setup();
    await tick();

    await tick();
    await tick();
    expect(board.state.reads).toBe(0);
    board.copy("not a link");
    await tick();
    await tick();

    expect(board.state.reads).toBe(1);
  });

  it("offers the same link once in ten minutes, however often it is copied", async () => {
    const { board, offers, tick } = setup();
    await tick();

    board.copy(LINK);
    await tick();
    board.copy(LINK);
    await tick();

    expect(offers).toHaveLength(1);
  });

  it("offers nothing for a link a job has", async () => {
    const { board, offers, tick } = setup({ jobs: [LINK] });
    await tick();

    board.copy(LINK);
    await tick();

    expect(offers).toEqual([]);
  });

  it("offers nothing for text that is not a listed link", async () => {
    const { board, offers, settings, tick } = setup();
    await tick();

    board.copy("https://x.example/page.html");
    await tick();
    settings.extensions = ["html"];
    board.copy("https://x.example/page.html");
    await tick();

    expect(offers).toHaveLength(1);
  });

  it("does not look at all when the system refuses access", async () => {
    const { board, tick } = setup({ access: "blocked" });

    board.copy(LINK);
    await tick();

    expect(board.state.counts).toBe(0);
  });

  it("looks only while focused when the system shows the clipboard to a focused window only", async () => {
    const { board, settings, offers, tick } = setup({ access: "focused-only" });
    await tick();
    settings.isFocused = false;
    board.copy(LINK);
    await tick();
    expect(board.state.counts).toBe(1);

    settings.isFocused = true;
    await tick();

    expect(offers).toHaveLength(1);
  });

  it("says once that it cannot read, and again after it worked in between", async () => {
    const { board, failures, tick } = setup();
    board.state.failure = new Error("gone");
    await tick();
    await tick();
    board.state.failure = undefined;
    await tick();
    board.state.failure = new Error("gone again");
    await tick();

    expect(failures).toHaveLength(2);
  });

  it("tries again for a copy it could not read, and offers it once it can", async () => {
    const { board, offers, tick } = setup();
    await tick();
    board.copy(LINK);
    board.state.readFailure = new Error("another program has the clipboard");
    await tick();
    expect(offers).toEqual([]);

    board.state.readFailure = undefined;
    await tick();

    expect(offers).toHaveLength(1);
  });

  it("stops looking once stopped", async () => {
    const { board, stop, tick } = setup();
    await tick();
    stop();

    board.copy(LINK);
    await tick();

    expect(board.state.reads).toBe(0);
  });
});
