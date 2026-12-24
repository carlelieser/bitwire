import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { SEARCH_DEBOUNCE_MS, SEARCH_MAX_WAIT_MS } from "../jobs/search";
import { DEFAULTS } from "../settings/client";
import { person, settle, settleReads } from "../testing/user";
import type { Actions, PaletteContext } from "./commands";
import { PaletteHost } from "./PaletteHost";

const job = (id: string, name: string) => ({ id, name }) as JobView;

/** Reads wait until the test answers or refuses them, newest last. */
function pendingReads() {
  const reads: { query: string; answer: (jobs: JobView[]) => void; refuse: (reason: string) => void }[] = [];
  const findDownloads: Actions["findDownloads"] = (query) => new Promise((resolve, reject) => reads.push({ query, answer: resolve, refuse: (reason) => reject(new Error(reason)) }));
  return { reads, findDownloads };
}

function mountPalette(findDownloads: Actions["findDownloads"], changes: Partial<PaletteContext> = {}) {
  const none = () => Promise.resolve();
  const calls: string[] = [];
  const actions: Actions = {
    jobAction: () => undefined,
    setSpeedLimit: none,
    showJob: () => undefined,
    showView: () => undefined,
    openSettings: none,
    add: () => undefined,
    searchDownloads: (text) => void calls.push(`search:${text}`),
    findDownloads,
    pauseAll: none,
    resumeAll: none,
    patchSettings: () => undefined,
    restartEngine: () => undefined,
    checkForUpdates: none,
  };
  const context: PaletteContext = { isDimmed: false, isMac: true, selection: [], queueNames: new Map(), categoryNames: new Map(), counts: null, settings: DEFAULTS, speedLimit: { current: null, presets: [] }, actions, ...changes };
  render(() => <PaletteHost context={() => context} />);
  return calls;
}

const options = () => screen.queryAllByRole("option").map((option) => option.textContent);
const pause = () => vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);

async function openPalette() {
  const user = person();
  await user.keyboard("{Meta>}k{/Meta}");
  settle();
  return user;
}

describe("the palette's downloads read", () => {
  it("reads once, for the text typed last, after typing has paused", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();

    await user.keyboard("ubu");
    expect(reads).toEqual([]);
    await pause();

    expect(reads.map((read) => read.query)).toEqual(["ubu"]);
  });

  it("reads at the latest a second after a run's first keystroke, however steadily the typing goes on", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    const step = SEARCH_DEBOUNCE_MS - 50;

    for (let elapsed = 0; elapsed + step < SEARCH_MAX_WAIT_MS; elapsed += step) {
      await user.keyboard("a");
      await vi.advanceTimersByTimeAsync(step);
    }
    expect(reads).toEqual([]);
    await vi.advanceTimersByTimeAsync(SEARCH_MAX_WAIT_MS);

    expect(reads).toHaveLength(1);
  });

  it("shows the answer for the text typed last, and never one for an older text", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("u");
    await pause();
    await user.keyboard("b");
    await pause();

    expect(reads.map((read) => read.query)).toEqual(["u", "ub"]);
    reads[1]?.answer([job("new", "ub-new.iso")]);
    await settleReads();
    reads[0]?.answer([job("old", "u-old.iso")]);
    await settleReads();

    expect(options()).toContain("ub-new.iso");
    expect(options()).not.toContain("u-old.iso");
  });

  it("shows no row of an older text while the newer text waits to be read", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("u");
    await pause();
    reads[0]?.answer([job("old", "u-old.iso")]);
    await settleReads();
    expect(options()).toContain("u-old.iso");

    await user.keyboard("b");

    expect(options()).not.toContain("u-old.iso");
  });

  it("reads nothing for an empty query", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard(" ");
    await vi.advanceTimersByTimeAsync(SEARCH_MAX_WAIT_MS);

    expect(reads).toEqual([]);
  });
});

describe("a read that fails", () => {
  const FAILED = "Bitwire couldn't search your downloads: The search is too long.";

  it("shows a row that cannot be chosen for the text in the field", async () => {
    const { reads, findDownloads } = pendingReads();
    const calls = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("zz");
    await pause();
    reads[0]?.refuse("The search is too long.");
    await settleReads();

    expect(options()).toEqual(["Search downloads for 'zz'", FAILED]);
    fireEvent.click(screen.getByRole("option", { name: FAILED }));
    expect(calls).toEqual([]);
    expect(screen.getByRole("option", { name: FAILED }).getAttribute("aria-disabled")).toBe("true");
  });

  it("shows nothing for a text typed past", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("zz");
    await pause();
    await user.keyboard("y");
    reads[0]?.refuse("The search is too long.");
    await settleReads();

    expect(options()).not.toContain(FAILED);
  });
});

describe("while the engine is away", () => {
  const AWAY = "Downloads can't be searched while Bitwire's engine is disconnected.";

  it("shows one note that cannot be chosen, skipped by the arrow keys, beside the search row", async () => {
    window.HTMLElement.prototype.scrollIntoView = () => undefined;
    const calls = mountPalette(() => Promise.reject(new Error("never asked")), { isDimmed: true });
    const user = await openPalette();
    await user.keyboard("ubu");

    expect(options()).toEqual(["Search downloads for 'ubu'", AWAY]);
    const note = screen.getByRole("option", { name: AWAY });
    const search = screen.getByRole("option", { name: "Search downloads for 'ubu'" });
    expect(note.getAttribute("aria-disabled")).toBe("true");
    await user.keyboard("{ArrowDown}");
    expect(search.getAttribute("aria-selected")).toBe("true");
    await user.keyboard("{ArrowUp}");
    expect(search.getAttribute("aria-selected")).toBe("true");
    fireEvent.mouseMove(note);
    fireEvent.click(note);
    expect(note.getAttribute("aria-selected")).toBe("false");
    expect(calls).toEqual([]);
    await user.keyboard("{Enter}");
    settle();
    expect(calls).toEqual(["search:ubu"]);
  });
});
