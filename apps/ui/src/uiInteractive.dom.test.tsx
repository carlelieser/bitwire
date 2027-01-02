import { describe, expect, it } from "vitest";

import { SCENARIOS } from "./preview/scenario";
import { mountMainWindow } from "./testing/mainWindow";

describe("ui.interactive mark (#329)", () => {
  it("is sent once when the list is drawn, including an empty list, and not again on reconnect", async () => {
    const { shellCalls, reconnect } = await mountMainWindow(SCENARIOS.empty);
    expect(shellCalls.filter((call) => call === "uiInteractive")).toHaveLength(1);
    await reconnect();
    expect(shellCalls.filter((call) => call === "uiInteractive")).toHaveLength(1);
  });

  it("is not sent while the welcome flow shows", async () => {
    const { shellCalls } = await mountMainWindow(SCENARIOS.welcome);
    expect(shellCalls).not.toContain("uiInteractive");
  });
});
