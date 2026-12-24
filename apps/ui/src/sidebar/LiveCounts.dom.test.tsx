import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settle } from "../testing/user";
import { COUNTS_WINDOW_MS } from "./liveCounts";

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
    await vi.advanceTimersByTimeAsync(COUNTS_WINDOW_MS);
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
