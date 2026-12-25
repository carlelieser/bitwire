// Every ending of the welcome flow lands the window on All; a view asked for
// during the flow, which is carried out after it, decides otherwise (P-111).

import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const click = async (name: string) => {
  await person().click(screen.getByRole("button", { name }));
  await settleReads();
};
const lastStored = () => localStorage.getItem("sidebar-view");
const REFUSING = (engine: FakeEngine) => {
  engine.settingsPatch = () => Promise.reject(new Error("the settings are read-only"));
};

interface Ending {
  name: string;
  prepare?: (engine: FakeEngine) => void;
  end: (engine: FakeEngine) => Promise<void>;
}

const ENDINGS: Ending[] = [
  { name: "Done", end: async () => (await click("Get started"), await click("Done")) },
  { name: "Skip", end: async () => (await click("Get started"), await click("Skip")) },
  { name: "Skip setup", end: () => click("Skip setup") },
  { name: "Open Bitwire anyway", prepare: REFUSING, end: async () => (await click("Skip setup"), await click("Open Bitwire anyway")) },
  {
    name: "the other-window close",
    end: async (engine) => {
      await engine.settingsPatch({ "welcome.version": 1 });
      await settleReads();
    },
  },
];

/** The window opened on another view than All the last time. */
const lastViewWasFailed = (engine: FakeEngine, prepare: Ending["prepare"]) => {
  prepare?.(engine);
  localStorage.setItem("sidebar-view", "state:failed");
};

describe.each(ENDINGS)("ending the flow with $name", ({ prepare, end }) => {
  it("lands on All", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.welcome, (fake) => lastViewWasFailed(fake, prepare));

    await end(engine);

    expect(screen.queryByRole("heading", { name: "Welcome to Bitwire" })).toBeNull();
    expect(lastStored()).toBe("all");
  });

  it("lands on the view a request held during the flow asked for", async () => {
    const { engine, showView } = await mountMainWindow(SCENARIOS.welcome, (fake) => lastViewWasFailed(fake, prepare));
    showView("state:paused");

    await end(engine);

    expect(lastStored()).toBe("state:paused");
  });
});
