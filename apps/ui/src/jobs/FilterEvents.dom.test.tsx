import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { BUSY_TICK_MS } from "../preview/searchJobs";
import { QUEUE_WORK } from "../preview/queues";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./search";

const button = () => screen.getByRole("button", { name: /^Filter/ });

const NOW = 1_800_000_000;

/** The busy engine ticks `count` times, and the search has its pauses between. */
async function ticks(engine: { tick: (now: number) => void }, count: number) {
  for (let beat = 1; beat <= count; beat += 1) {
    engine.tick(NOW + beat);
    await vi.advanceTimersByTimeAsync(BUSY_TICK_MS);
  }
  await settleReads();
}

async function tickDownloading() {
  const user = person();
  await user.click(button());
  await user.click(screen.getByRole("checkbox", { name: "Downloading" }));
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settleReads();
  await user.keyboard("{Escape}");
}

describe("a queue filter", () => {
  it("leaves the filters when its queue is removed, so the engine is never asked for a queue it does not know", async () => {
    const { engine } = await mountMainWindow(SCENARIOS["search-filter"]);
    const user = person();
    await user.click(button());
    await user.click(within(screen.getByRole("dialog", { name: "Filter downloads" })).getByRole("button", { name: /^Queue/ }));
    await user.click(screen.getByRole("option", { name: "Work" }));
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await settleReads();
    expect(button().textContent).toBe("Filter · 1");
    expect(engine.queryReads.at(-1)?.queue).toBe(QUEUE_WORK);

    const reads = engine.queryReads.length;

    await engine.queueRemove({ id: QUEUE_WORK });
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await settleReads();

    expect(button().textContent).toBe("Filter");
    expect(engine.queryReads).toHaveLength(reads);
  });
});

describe("a state filter over a busy engine", () => {
  it("reads only the second of each download that changed state, never the whole answer again", async () => {
    const { engine } = await mountMainWindow(SCENARIOS["search-filter"]);
    await tickDownloading();
    const first = engine.queryReads.length;

    await ticks(engine, 50);

    const later = engine.queryReads.slice(first);
    expect(later.length).toBeGreaterThan(0);
    expect(later.every((read) => read.addedSince !== undefined && read.addedBefore === (read.addedSince ?? 0) + 1)).toBe(true);
    expect(later.every((read) => read.states !== undefined && read.query === undefined)).toBe(true);
  });

  it("keeps the filters while the engine is away and reads them again when it returns", async () => {
    const drops = { ...SCENARIOS["search-filter"], connection: { kind: "drops", afterMs: 3_000, recoversOn: 1 } } as const;
    const { engine } = await mountMainWindow(drops);
    await tickDownloading();

    await vi.advanceTimersByTimeAsync(10_000);
    await settleReads();
    await ticks(engine, 5);

    expect(button().textContent).toBe("Filter · 1");
    const wholeReads = engine.queryReads.filter((read) => read.addedSince === undefined);
    expect(wholeReads.length).toBeGreaterThanOrEqual(2);
  });
});
