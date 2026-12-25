// The window tells the shell while the welcome flow shows, so the tray and
// menu requests made meanwhile wait for it (P-103, P-109; #401).

import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const click = async (name: string) => {
  await person().click(screen.getByRole("button", { name }));
  await settleReads();
};
const told = (calls: string[]) => calls.filter((call) => call.startsWith("setupState "));

describe("the shell is told of the welcome flow", () => {
  it("that it is open, once, as the flow shows", async () => {
    const { shellCalls } = await mountMainWindow(SCENARIOS.welcome);

    expect(told(shellCalls)).toEqual(["setupState true"]);
  });

  it("that it ended, after Skip setup", async () => {
    const { shellCalls } = await mountMainWindow(SCENARIOS.welcome);

    await click("Skip setup");

    expect(told(shellCalls)).toEqual(["setupState true", "setupState false"]);
  });

  it("that it ended, after Done", async () => {
    const { shellCalls } = await mountMainWindow(SCENARIOS.welcome);

    await click("Get started");
    await click("Done");

    expect(told(shellCalls)).toEqual(["setupState true", "setupState false"]);
  });

  it("that it closed, when another client sets the mark", async () => {
    const { engine, shellCalls } = await mountMainWindow(SCENARIOS.welcome);

    await engine.settingsPatch({ "welcome.version": 1 });
    await settleReads();

    expect(told(shellCalls)).toEqual(["setupState true", "setupState false"]);
  });

  it("that it is open again when the flow is run again, and ended after", async () => {
    const { runSetup, shellCalls } = await mountMainWindow(SCENARIOS["welcome-rerun"]);
    expect(told(shellCalls)).toEqual([]);

    runSetup();
    await settleReads();
    expect(told(shellCalls)).toEqual(["setupState true"]);
    await click("Skip setup");

    expect(told(shellCalls)).toEqual(["setupState true", "setupState false"]);
  });

  it("not at all when the main window shows and no flow does", async () => {
    const { shellCalls } = await mountMainWindow(SCENARIOS.all);

    expect(told(shellCalls)).toEqual([]);
  });
});
