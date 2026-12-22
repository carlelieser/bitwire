import { describe, expect, it, vi } from "vitest";

import { RETRY_FIRST_MS } from "../detail/retry";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { settleReads } from "../testing/user";

const title = () => document.querySelector(".job-list-title")?.textContent ?? "";

describe("a remembered category view when the first read of the settings fails", () => {
  it("takes the category's name once a later read answers, with no resync", async () => {
    let isAnswering = false;
    await mountMainWindow(SCENARIOS.categories, (engine) => {
      localStorage.setItem("sidebar-view", "category:fonts");
      const read = engine.settingsGet;
      engine.settingsGet = async () => {
        if (!isAnswering) {
          throw new Error("the engine is not ready");
        }
        return read();
      };
    });
    expect(title()).toContain("Category");

    isAnswering = true;
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);
    await settleReads();

    expect(title()).toContain("Fonts");
  });
});
