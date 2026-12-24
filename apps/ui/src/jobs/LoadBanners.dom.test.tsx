import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";

const QUEUES_GONE = "Bitwire couldn't load your queues: the queues are gone";
const banner = () => screen.queryByText(QUEUES_GONE)?.closest(".bw-banner") ?? null;

/** The queues fail to read the first and third time, and answer the second. */
function queuesFailAtFirstAndThird(engine: FakeEngine) {
  const answer = engine.queueList;
  let reads = 0;
  engine.queueList = async () => {
    reads += 1;
    if (reads !== 2) {
      throw new Error("the queues are gone");
    }
    return answer();
  };
}

describe("the banner of a failed load", () => {
  it("is a polite status, goes when the queues are read again, and comes back as one when a read fails", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.all, queuesFailAtFirstAndThird);
    expect(banner()?.getAttribute("role")).toBe("status");

    await engine.queueCreate({ name: "Nightly", maxActive: 1 });
    await redrawn();
    expect(banner()).toBeNull();

    await engine.queueCreate({ name: "Weekly", maxActive: 1 });
    await redrawn();
    expect(banner()?.getAttribute("role")).toBe("status");
  });

  it("holds nothing that takes focus, so focus stays where it was when the banner goes", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.all, queuesFailAtFirstAndThird);
    const search = screen.getByRole("searchbox");
    search.focus();
    expect(banner()?.querySelector("a, button, input, select, textarea, [tabindex]")).toBeNull();

    await engine.queueCreate({ name: "Nightly", maxActive: 1 });
    await redrawn();

    expect(banner()).toBeNull();
    expect(document.activeElement).toBe(search);
  });

  it("shows one failure at a time, and the next when the first goes", async () => {
    await mountMainWindow(SCENARIOS["load-retry"]);
    const reason = "the engine is not ready";
    expect(screen.getByText(`Bitwire couldn't load your downloads: ${reason}`)).toBeTruthy();

    await vi.advanceTimersByTimeAsync(1000);
    await redrawn();

    expect(screen.queryByText(/couldn't load your downloads/)).toBeNull();
    expect(screen.getByText(`Bitwire couldn't load your queues: ${reason}`)).toBeTruthy();
  });
});
