import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { BUSY_NAMES } from "../preview/searchJobs";
import { QUEUE_WORK } from "../preview/queues";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./searchQuery";

const button = () => screen.getByRole("button", { name: /^Filter/ });
const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const rowNames = () => within(screen.getByRole("grid", { name: "Downloads" })).queryAllByRole("row").slice(1).map((row) => row.querySelector(".file-name")?.textContent ?? "");
const busyRows = () => rowNames().filter((name) => (BUSY_NAMES as readonly string[]).includes(name));

const NOW = 1_800_000_000;

/** One tick of the busy engine, and the list's next redraw. */
async function tick(engine: { tick: (now: number) => void }, beat: number) {
  engine.tick(NOW + beat);
  await settleReads();
  await redrawn();
}

async function tickState(label: string) {
  const user = person();
  await user.click(button());
  await user.click(screen.getByRole("checkbox", { name: label }));
  await settleReads();
  await user.keyboard("{Escape}");
}

describe("a queue filter", () => {
  it("leaves the filters when its queue is removed, so the list is not narrowed by a queue that is gone", async () => {
    const { engine } = await mountMainWindow(SCENARIOS["search-filter"]);
    const user = person();
    await user.click(button());
    await user.click(within(screen.getByRole("dialog", { name: "Filter downloads" })).getByRole("button", { name: /^Queue/ }));
    await user.click(screen.getByRole("option", { name: "Work" }));
    await settleReads();
    expect(button().textContent).toBe("Filter · 1");

    await engine.queueRemove({ id: QUEUE_WORK });
    await settleReads();

    expect(button().textContent).toBe("Filter");
    expect(engine.queryReads).toHaveLength(0);
  });
});

describe("a state filter over a busy engine", () => {
  it("lists a download once its state enters the filter and drops it as it leaves, without a search read", async () => {
    const { engine } = await mountMainWindow(SCENARIOS["search-filter"]);
    await tickState("Paused");
    expect(busyRows()).toEqual([]);

    await tick(engine, 1);
    expect(new Set(busyRows())).toEqual(new Set(BUSY_NAMES));
    await tick(engine, 2);
    expect(busyRows()).toEqual([]);
    await tick(engine, 3);
    expect(new Set(busyRows())).toEqual(new Set(BUSY_NAMES));

    expect(engine.queryReads).toHaveLength(0);
    expect(document.querySelector("[aria-busy='true']")).toBeNull();
  });

  it("with a query checks the jobs a state change touched by their ids, with the query and the filter, and never reads the list from the top", async () => {
    const { engine } = await mountMainWindow(SCENARIOS["search-filter"]);
    await person().type(field(), "busy");
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await settleReads();
    await tickState("Paused");
    const reads = engine.queryReads.length;

    await tick(engine, 1);
    await tick(engine, 2);

    const checks = engine.queryReads.slice(reads);
    expect(checks.length).toBeGreaterThan(0);
    expect(checks.every((read) => read.query === "busy" && read.states?.includes("paused") === true)).toBe(true);
    expect(checks.every((read) => read.ids !== undefined || read.limit === 1)).toBe(true);
  });

  it("keeps the filters while the engine is away and reads the list with them and the query when it returns", async () => {
    const drops = { ...SCENARIOS["search-filter"], connection: { kind: "drops", afterMs: 3_000, recoversOn: 1 } } as const;
    const { engine } = await mountMainWindow(drops);
    await person().type(field(), "busy");
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
    await settleReads();
    await tickState("Paused");
    const reads = engine.queryReads.length;

    await vi.advanceTimersByTimeAsync(10_000);
    await settleReads();

    expect(button().textContent).toBe("Filter · 1");
    expect(engine.queryReads.length).toBeGreaterThan(reads);
    expect(engine.queryReads.slice(reads).every((read) => read.states?.includes("paused") === true && read.query === "busy")).toBe(true);
  });
});
