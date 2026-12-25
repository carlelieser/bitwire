import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { SEARCH_DEBOUNCE_MS, SEARCH_MAX_WAIT_MS } from "../jobs/pause";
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

function mountPalette(findDownloads: Actions["findDownloads"], isAway = false) {
  window.HTMLElement.prototype.scrollIntoView = () => undefined;
  const none = () => Promise.resolve();
  const calls: string[] = [];
  const actions: Actions = {
    jobAction: () => undefined,
    setSpeedLimit: none,
    showJob: () => undefined,
    showDownload: (id, name) => (calls.push(`show:${id}:${name}`), none()),
    showView: () => undefined,
    openSettings: none,
    add: () => undefined,
    searchDownloads: (text) => void calls.push(`search:${text}`),
    findDownloads,
    pauseAll: none,
    resumeAll: none,
    patchSettings: (changes) => void calls.push(`patch:${JSON.stringify(changes)}`),
    restartEngine: () => undefined,
    checkForUpdates: none,
  };
  const [isDimmed, setDimmed] = createSignal(isAway);
  const [limit, setLimit] = createSignal<number | null>(null);
  const context = (): PaletteContext => ({ isDimmed: isDimmed(), isMac: true, selection: [], queueNames: new Map(), categoryNames: new Map(), counts: null, settings: DEFAULTS, speedLimit: { current: limit(), presets: [] }, actions });
  render(() => <PaletteHost context={context} />);
  return { calls, setDimmed, setLimit };
}

const options = () => screen.queryAllByRole("option").map((option) => option.textContent);
const selected = () => screen.queryAllByRole("option").filter((option) => option.getAttribute("aria-selected") === "true").map((option) => option.textContent);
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
    const gap = SEARCH_MAX_WAIT_MS / 10;
    expect(gap).toBeLessThan(SEARCH_DEBOUNCE_MS);

    for (let elapsed = 0; elapsed + gap < SEARCH_MAX_WAIT_MS; elapsed += gap) {
      await user.keyboard("a");
      await vi.advanceTimersByTimeAsync(gap);
    }
    await user.keyboard("a");
    await vi.advanceTimersByTimeAsync(gap - 1);
    expect(reads).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);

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

  it("is not read again when something else in the window changes", async () => {
    const { reads, findDownloads } = pendingReads();
    const { setLimit } = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("ub");
    await pause();
    reads[0]?.answer([job("j1", "ub.iso")]);
    await settleReads();

    setLimit(1_000_000);
    await vi.advanceTimersByTimeAsync(SEARCH_MAX_WAIT_MS);

    expect(reads).toHaveLength(1);
    expect(options()).toContain("ub.iso");
  });

  it("reads nothing for an empty query", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard(" ");
    await vi.advanceTimersByTimeAsync(SEARCH_MAX_WAIT_MS);

    expect(reads).toEqual([]);
  });

  it("closes the palette and asks the window to show the chosen download, as of its read", async () => {
    const { reads, findDownloads } = pendingReads();
    const { calls } = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("ub");
    await pause();
    reads[0]?.answer([job("j1", "ub.iso")]);
    await settleReads();

    await user.click(screen.getByRole("option", { name: "ub.iso" }));
    settle();

    expect(screen.queryByRole("combobox")).toBeNull();
    expect(calls).toEqual(["show:j1:ub.iso"]);
  });
});

describe("the highlighted row", () => {
  it("stays the same row when a late answer inserts rows above it, and Enter runs that row", async () => {
    const { reads, findDownloads } = pendingReads();
    const { calls } = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("theme");
    await user.keyboard("{ArrowDown}");
    const before = selected();
    expect(before).toEqual(["Theme: Dark"]);
    await pause();

    reads[0]?.answer([job("j1", "theme-song.mp3")]);
    await settleReads();
    expect(options()[0]).toBe("theme-song.mp3");
    expect(selected()).toEqual(before);
    await user.keyboard("{Enter}");
    settle();

    expect(calls).toEqual(['patch:{"theme":"dark"}']);
  });

  it("follows the first row that can be chosen when a Downloads group arrives above it, and Enter runs that row", async () => {
    const { reads, findDownloads } = pendingReads();
    const { calls } = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("theme");
    expect(selected()).toEqual(["Theme: Light"]);
    await pause();

    reads[0]?.answer([job("j1", "theme-song.mp3")]);
    await settleReads();
    expect(options()[0]).toBe("theme-song.mp3");
    expect(selected()).toEqual(["theme-song.mp3"]);
    await user.keyboard("{Enter}");
    settle();

    expect(calls).toEqual(["show:j1:theme-song.mp3"]);
  });

  it("keeps the highlight on the row the person moved it to, by identity, when a group arrives above", async () => {
    const { reads, findDownloads } = pendingReads();
    const { calls } = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("theme");
    await user.keyboard("{ArrowDown}{ArrowUp}{ArrowDown}");
    const chosen = selected();
    expect(chosen).toEqual(["Theme: Dark"]);
    await pause();

    reads[0]?.answer([job("j1", "theme-song.mp3"), job("j2", "theme-two.mp3")]);
    await settleReads();
    expect(selected()).toEqual(chosen);
    await user.keyboard("{Enter}");
    settle();

    expect(calls).toEqual(['patch:{"theme":"dark"}']);
  });

  it("goes back to the first row that can be chosen with each new keystroke, after the person moved the highlight", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("theme");
    await user.keyboard("{ArrowDown}");
    expect(selected()).toEqual(["Theme: Dark"]);
    await pause();
    reads[0]?.answer([job("j1", "theme-song.mp3")]);
    await settleReads();
    expect(selected()).toEqual(["Theme: Dark"]);

    await user.keyboard("s");
    await pause();
    reads[1]?.answer([job("j2", "themes.zip")]);
    await settleReads();

    expect(options()[0]).toBe("themes.zip");
    expect(selected()).toEqual(["themes.zip"]);
  });

  it("moves to the first row when the highlighted row vanishes, and Enter does nothing until a key moves it", async () => {
    const { reads, findDownloads } = pendingReads();
    const { calls, setDimmed } = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("ab");
    await pause();
    reads[0]?.answer([job("j1", "ab-one.iso"), job("j2", "ab-two.iso")]);
    await settleReads();
    await user.keyboard("{ArrowDown}");
    expect(selected()).toEqual(["ab-two.iso"]);

    setDimmed(true);
    await settleReads();
    expect(selected()).toEqual(["Search downloads for 'ab'"]);
    await user.keyboard("{Enter}");
    settle();
    expect(calls).toEqual([]);
    await user.keyboard("{ArrowDown}");
    await user.keyboard("{Enter}");
    settle();

    expect(calls).toEqual(["search:ab"]);
  });
});

describe("a read that fails", () => {
  const FAILED = "Bitwire couldn't search your downloads: The search is too long.";
  const status = () => screen.getByRole("status").textContent;

  it("shows a row that cannot be chosen for the text in the field, and the count leaves it out", async () => {
    const { reads, findDownloads } = pendingReads();
    const { calls } = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("theme");
    await pause();
    reads[0]?.refuse("The search is too long.");
    await settleReads();

    expect(options()).toContain(FAILED);
    expect(status()).toBe("2 results");
    fireEvent.click(screen.getByRole("option", { name: FAILED }));
    expect(calls).toEqual([]);
    expect(screen.getByRole("option", { name: FAILED }).getAttribute("aria-disabled")).toBe("true");
  });

  it("is skipped by the arrow keys when it sits between rows that can be chosen", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("theme");
    await pause();
    reads[0]?.refuse("The search is too long.");
    await settleReads();
    expect(selected()).toEqual(["Theme: Light"]);

    await user.keyboard("{ArrowUp}");

    expect(selected()).toEqual(["Theme: Dark"]);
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

  it("is tried again when typing goes on", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("zz");
    await pause();
    reads[0]?.refuse("The search is too long.");
    await settleReads();

    await user.keyboard("y");
    await pause();
    reads[1]?.answer([job("j1", "zzy.iso")]);
    await settleReads();

    expect(reads.map((read) => read.query)).toEqual(["zz", "zzy"]);
    expect(options()).toContain("zzy.iso");
    expect(options()).not.toContain(FAILED);
  });
});

describe("while the engine is away", () => {
  const AWAY = "Downloads can't be searched while Bitwire's engine is disconnected.";

  it("shows one note that cannot be chosen, skipped by the arrow keys, beside the search row, and reads nothing", async () => {
    const { reads, findDownloads } = pendingReads();
    const { calls } = mountPalette(findDownloads, true);
    const user = await openPalette();
    await user.keyboard("ubu");
    await vi.advanceTimersByTimeAsync(SEARCH_MAX_WAIT_MS);

    expect(reads).toEqual([]);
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

  it("reads the text shown when the engine returns, with no edit", async () => {
    const { reads, findDownloads } = pendingReads();
    const { setDimmed } = mountPalette(findDownloads, true);
    const user = await openPalette();
    await user.keyboard("ubu");
    await vi.advanceTimersByTimeAsync(SEARCH_MAX_WAIT_MS);
    expect(reads).toEqual([]);

    setDimmed(false);
    await pause();
    reads[0]?.answer([job("j1", "ubuntu.iso")]);
    await settleReads();

    expect(reads.map((read) => read.query)).toEqual(["ubu"]);
    expect(options()).toContain("ubuntu.iso");
  });

  it("replaces a failure from a dropped connection once the engine returns, and drops a read that answers while away", async () => {
    const { reads, findDownloads } = pendingReads();
    const { setDimmed } = mountPalette(findDownloads);
    const user = await openPalette();
    await user.keyboard("ubu");
    await pause();
    setDimmed(true);
    await settleReads();
    reads[0]?.refuse("The engine connection closed.");
    await settleReads();
    expect(options().filter((label) => label?.startsWith("Bitwire couldn't"))).toEqual([]);
    expect(options()).toContain(AWAY);

    setDimmed(false);
    await pause();
    reads[1]?.answer([job("j1", "ubuntu.iso")]);
    await settleReads();

    expect(options()).toContain("ubuntu.iso");
    expect(options()).not.toContain(AWAY);
  });
});
