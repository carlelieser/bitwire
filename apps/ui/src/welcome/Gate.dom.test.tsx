import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const welcome = () => screen.queryByRole("heading", { name: "Welcome to Bitwire" });
const isWindowShown = () => document.querySelector(".window:not([aria-busy])") !== null;

describe("the main window's first screen", () => {
  it("shows the flow, and not the window, for a data folder nobody has set up", async () => {
    await mountMainWindow(SCENARIOS.welcome);

    expect(welcome()).not.toBeNull();
    expect(document.querySelector(".window")).toBeNull();
  });

  it("shows the window for a data folder that is set up", async () => {
    await mountMainWindow(SCENARIOS.all);

    expect(welcome()).toBeNull();
    expect(isWindowShown()).toBe(true);
  });

  it("shows the window's skeleton while the value is unread", async () => {
    await mountMainWindow(SCENARIOS.welcome, (engine) => {
      engine.settingsGet = () => new Promise(() => undefined);
    });

    expect(welcome()).toBeNull();
    expect(document.querySelector(".window[aria-busy='true']")).not.toBeNull();
  });

  it("shows the window when the value cannot be read", async () => {
    await mountMainWindow(SCENARIOS.welcome, (engine) => {
      engine.settingsGet = () => Promise.reject(new Error("the settings are unreadable"));
    });

    expect(welcome()).toBeNull();
    expect(isWindowShown()).toBe(true);
  });

  it("keeps the window when the mark is cleared while it shows", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.all);

    await engine.settingsReset({ keys: ["welcome.version"] });
    await settleReads();

    expect(welcome()).toBeNull();
    expect(isWindowShown()).toBe(true);
  });

  it("lands on All with its first-run empty state, whatever view was open last", async () => {
    await mountMainWindow(SCENARIOS.welcome, () => localStorage.setItem("sidebar-view", "state:failed"));

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(welcome()).toBeNull();
    expect(screen.getByText("No downloads yet")).toBeTruthy();
    expect(localStorage.getItem("sidebar-view")).toBe("all");
  });
});
