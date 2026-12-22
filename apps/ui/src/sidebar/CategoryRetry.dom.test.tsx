import { describe, expect, it, vi } from "vitest";

import { RETRY_FIRST_MS } from "../detail/retry";
import type { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { settleReads } from "../testing/user";

const title = () => document.querySelector(".job-list-title")?.textContent ?? "";

describe("a remembered category view when the first read of the settings fails", () => {
  const failingFirst = (answering: () => boolean) => (engine: FakeEngine) => {
    localStorage.setItem("sidebar-view", "category:fonts");
    const read = engine.settingsGet;
    engine.settingsGet = async () => {
      if (!answering()) {
        throw new Error("the engine is not ready");
      }
      return read();
    };
  };

  it("takes the category's name once a later read answers, with no resync", async () => {
    let isAnswering = false;
    await mountMainWindow(SCENARIOS.categories, failingFirst(() => isAnswering));
    expect(title()).toContain("Category");

    isAnswering = true;
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);
    await settleReads();

    expect(title()).toContain("Fonts");
  });

  it("takes it as soon as the engine returns, without waiting for the delay", async () => {
    let isAnswering = false;
    const { reconnect } = await mountMainWindow(SCENARIOS.categories, failingFirst(() => isAnswering));
    expect(title()).toContain("Category");

    isAnswering = true;
    await reconnect();
    await settleReads();

    expect(title()).toContain("Fonts");
  });
});
