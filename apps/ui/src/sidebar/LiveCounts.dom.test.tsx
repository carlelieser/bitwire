import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { FakeEngine } from "../preview/engine";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settle, settleReads } from "../testing/user";

const NAV = () => within(screen.getByRole("navigation", { name: "Views" }));
const title = () => document.querySelector(".job-list-title .count")?.textContent ?? "";
const allEntry = () => NAV().getByRole("button", { name: /^All/ });

/** The engine reports 4,321 jobs in all and 12 failed, whatever the list holds. */
function reportsOwnNumbers(engine: { jobCounts: () => Promise<unknown> }) {
  engine.jobCounts = async () => ({ all: 4321, states: [{ state: "failed", count: 12 }], queues: [], categories: [] });
}

describe("the counts the window shows", () => {
  it("are the engine's: the sidebar and the title of the list", async () => {
    await mountMainWindow(SCENARIOS.all, reportsOwnNumbers);
    await vi.advanceTimersByTimeAsync(150);
    await redrawn();

    expect(allEntry().querySelector(".sidebar-count")?.textContent).toBe("4,321");
    expect(title()).toBe("· 4,321");
  });

  it("are the engine's in the palette, which offers Resume all only where the engine counts a paused download", async () => {
    await mountMainWindow(SCENARIOS.all, (engine) => {
      engine.jobCounts = async () => ({ all: 3, states: [{ state: "active", count: 3 }], queues: [], categories: [] });
    });
    const user = person();

    await user.keyboard("{Control>}k{/Control}");
    settle();
    await user.keyboard("resume all");

    expect(screen.queryByRole("option", { name: /^Resume all/ })).toBeNull();
  });

  it("make the palette offer Resume all where the engine counts a paused download", async () => {
    await mountMainWindow(SCENARIOS.all, (engine) => {
      engine.jobCounts = async () => ({ all: 3, states: [{ state: "paused", count: 2 }], queues: [], categories: [] });
    });
    const user = person();

    await user.keyboard("{Control>}k{/Control}");
    settle();
    await user.keyboard("resume all");

    expect(screen.getByRole("option", { name: /^Resume all/ })).toBeTruthy();
  });
});

const allCount = () => allEntry().querySelector(".sidebar-count")?.textContent;

describe("the count of all downloads while the list changes", () => {
  it("goes up by one after a download is added, and back down after it is removed", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.all);
    await vi.advanceTimersByTimeAsync(150);
    await redrawn();
    const before = Number(allCount()?.replace(/,/g, ""));
    expect(before).toBeGreaterThan(0);

    const { jobs } = await engine.jobAdd({ inputs: ["https://files.example/new-one.iso"] });
    await vi.advanceTimersByTimeAsync(150);
    await redrawn();
    expect(allCount()).toBe(String(before + 1));
    expect(title()).toBe(`· ${before + 1}`);

    await engine.jobRemove({ ids: jobs.map((job) => job.id) });
    await vi.advanceTimersByTimeAsync(150);
    await redrawn();
    expect(allCount()).toBe(String(before));
  });
});

/** The engine goes away after 3 s and never comes back (the `engine-stops` scenario). */
async function mountedThenAway() {
  const window = await mountMainWindow(SCENARIOS["engine-stops"]);
  const countReads = () => countCalls.length;
  const countCalls: string[] = [];
  const call = window.transport.call.bind(window.transport);
  window.transport.call = (method, params) => (method === "job.counts" && countCalls.push(method), call(method, params));
  await vi.advanceTimersByTimeAsync(3000);
  await redrawn();
  return { ...window, countReads };
}

async function addOne(engine: FakeEngine) {
  await engine.jobAdd({ inputs: ["https://files.example/while-away.iso"] });
  await vi.advanceTimersByTimeAsync(1000);
  await settleReads();
}

describe("the counts while the engine is away", () => {
  it("are not read for what changes meanwhile, so the dimmed window raises no counts error", async () => {
    const { engine, countReads } = await mountedThenAway();

    await addOne(engine);

    expect(countReads()).toBe(0);
    expect(screen.queryByText(/couldn't load your download counts/)).toBeNull();
  });
});

describe("the counts when the first reads fail", () => {
  const BANNER = "Bitwire couldn't load your download counts: the engine is not ready.";

  it("show no number and say why, then show the numbers and take the message away when a retry answers", async () => {
    await mountMainWindow(SCENARIOS["counts-retry"]);
    expect(screen.getByText(BANNER)).toBeTruthy();
    expect(allCount()).toBeUndefined();

    await vi.advanceTimersByTimeAsync(6749);
    expect(allCount()).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    await redrawn();

    expect(Number(allCount())).toBeGreaterThan(0);
    expect(screen.queryByText(BANNER)).toBeNull();
  });
});

describe("a failed load of something else while the counts recover", () => {
  it("keeps its message when the counts answer", async () => {
    await mountMainWindow(SCENARIOS["counts-retry"], (engine) => {
      engine.queueList = async () => {
        throw new Error("the queues are gone");
      };
    });
    expect(screen.getByText("Bitwire couldn't load your queues: the queues are gone")).toBeTruthy();

    await vi.advanceTimersByTimeAsync(6750);
    await redrawn();

    expect(Number(allCount())).toBeGreaterThan(0);
    expect(screen.getByText("Bitwire couldn't load your queues: the queues are gone")).toBeTruthy();
  });
});
