// Running the welcome flow again from Settings → General (FEATURES F-5.1, P-75):
// it starts from the current values, changes only what the person changes, and
// ends on the view and selection the person had.

import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import type { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { RERUN_FOLDER } from "../preview/welcomeSettings";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { CHOSEN, chooseFolder } from "../testing/welcomeFlow";

const RERUN = SCENARIOS["welcome-rerun"];
const flow = () => screen.queryByRole("heading", { name: /Welcome to Bitwire|Where should downloads go\?/ });
const press = async (name: string) => {
  await person().click(screen.getByRole("button", { name }));
  await settleReads();
};
/** The window's list is built again after the flow and shows what the engine says on its next beat. */
const pressAndBack = async (name: string) => {
  await press(name);
  await redrawn();
};
const lastView = (calls: string[]) => calls.filter((call) => call.startsWith("viewShown ")).at(-1);
const selectedRows = () => within(screen.getByRole("grid", { name: "Downloads" })).queryAllByRole("row").filter((row) => row.getAttribute("aria-selected") === "true");
const PAUSED = () => localStorage.setItem("sidebar-view", "state:paused");

/** The window on Paused with its first download selected, then the request from Settings. */
async function runningAgainFromPaused() {
  const window = await mountMainWindow(RERUN, PAUSED);
  await person().click(within(screen.getByRole("grid", { name: "Downloads" })).getAllByRole("row")[1] as HTMLElement);
  const before = selectedRows().map((row) => row.textContent);
  window.runSetup();
  await settleReads();
  return { ...window, before };
}

describe("the flow, run again", () => {
  it("shows over the window on a request from Settings", async () => {
    const { runSetup } = await mountMainWindow(RERUN);
    expect(flow()).toBeNull();

    runSetup();
    await settleReads();

    expect(screen.getByRole("heading", { level: 1, name: "Welcome to Bitwire" })).toBeTruthy();
    expect(screen.queryByRole("grid", { name: "Downloads" })).toBeNull();
  });

  it("starts step 2 from the current folder and sorting, not the defaults", async () => {
    const { runSetup } = await mountMainWindow(RERUN);
    runSetup();
    await settleReads();

    await press("Get started");

    expect((screen.getByLabelText("Download folder") as HTMLInputElement).value).toBe(RERUN_FOLDER);
    expect(screen.getByRole("switch", { name: "Sort into category folders" }).getAttribute("aria-checked")).toBe("true");
  });

  it("ignores a second request while it is open", async () => {
    const { runSetup } = await mountMainWindow(RERUN);
    runSetup();
    await settleReads();
    await press("Get started");

    runSetup();
    await settleReads();

    expect(screen.getByRole("heading", { level: 1, name: "Where should downloads go?" })).toBeTruthy();
  });
});

describe("a request while the first run's flow is open", () => {
  it("changes nothing: the first run still writes the mark when it ends", async () => {
    const { engine, runSetup } = await mountMainWindow(SCENARIOS.welcome);
    const patch = vi.spyOn(engine, "settingsPatch");
    runSetup();
    await settleReads();

    await pressAndBack("Skip setup");

    expect(patch.mock.calls).toEqual([[{ "welcome.version": 1 }]]);
  });
});

describe("ending the flow run again", () => {
  it("with Skip setup writes nothing, the mark included", async () => {
    const { engine, runSetup } = await mountMainWindow(RERUN);
    const patch = vi.spyOn(engine, "settingsPatch");
    runSetup();
    await settleReads();

    await pressAndBack("Skip setup");

    expect(patch).not.toHaveBeenCalled();
    expect(screen.getByRole("grid", { name: "Downloads" })).toBeTruthy();
  });

  it("with Done writes what changed and not the mark", async () => {
    const { engine, runSetup } = await mountMainWindow(RERUN);
    const patch = vi.spyOn(engine, "settingsPatch");
    runSetup();
    await settleReads();
    await press("Get started");
    await chooseFolder();

    await pressAndBack("Done");

    expect(patch.mock.calls).toEqual([[{ "storage.default_dir": CHOSEN }]]);
    expect(screen.getByRole("grid", { name: "Downloads" })).toBeTruthy();
  });

  it("with Done and nothing changed writes nothing", async () => {
    const { engine, runSetup } = await mountMainWindow(RERUN);
    const patch = vi.spyOn(engine, "settingsPatch");
    runSetup();
    await settleReads();
    await press("Get started");

    await press("Done");

    expect(patch).not.toHaveBeenCalled();
  });

  it.each([
    ["Skip setup", async () => pressAndBack("Skip setup")],
    ["Done", async () => (await press("Get started"), await pressAndBack("Done"))],
  ])("with %s returns to the view and the selection the person had", async (_ending, end) => {
    const { shellCalls, before } = await runningAgainFromPaused();
    expect(before).toHaveLength(1);

    await end();

    expect(lastView(shellCalls)).toBe("viewShown state:paused");
    expect(localStorage.getItem("sidebar-view")).toBe("state:paused");
    expect(selectedRows().map((row) => row.textContent)).toEqual(before);
  });

  it("returns to the view chosen after a first run, not to the All that the first run landed on", async () => {
    const { runSetup, shellCalls } = await mountMainWindow(SCENARIOS.welcome);
    await pressAndBack("Skip setup");
    await person().click(screen.getByRole("button", { name: /^Paused/ }));
    runSetup();
    await settleReads();

    await pressAndBack("Skip setup");

    expect(lastView(shellCalls)).toBe("viewShown state:paused");
  });

  it("on the view a request held during it asked for", async () => {
    const { showView, shellCalls, runSetup } = await mountMainWindow(RERUN, PAUSED);
    runSetup();
    await settleReads();
    showView("state:failed");

    await press("Skip setup");

    expect(lastView(shellCalls)).toBe("viewShown state:failed");
  });

  it("shows no toast of another window having set it up", async () => {
    const { runSetup } = await mountMainWindow(RERUN);
    runSetup();
    await settleReads();

    await press("Skip setup");

    expect(screen.queryByText("Bitwire was set up from another window, so setup closed.")).toBeNull();
  });
});

describe("the flow, run again, when the engine refuses or stops", () => {
  const refusing = (engine: FakeEngine) => {
    engine.settingsPatch = () => Promise.reject(new Error("the disk is full"));
  };

  it("shows the re-run's own alert, with Try again and Keep current settings, and none of the first run's words", async () => {
    const { runSetup } = await mountMainWindow(RERUN, refusing);
    runSetup();
    await settleReads();
    await press("Get started");
    await chooseFolder();

    await press("Done");

    const alert = screen.getByRole("alert").textContent ?? "";
    expect(alert).toContain("Bitwire couldn't save your setup:");
    expect(alert).toContain("the disk is full");
    expect(alert).toContain("Your settings haven't changed.");
    expect(alert).not.toContain("Setup will show again");
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Open Bitwire anyway" })).toBeNull();
  });

  it("returns to the person's view with Keep current settings, writing nothing", async () => {
    const { shellCalls, runSetup, engine } = await mountMainWindow(RERUN, (fake) => (PAUSED(), refusing(fake)));
    runSetup();
    await settleReads();
    await press("Get started");
    await chooseFolder();
    await press("Done");
    const settingsGet = await engine.settingsGet();

    await pressAndBack("Keep current settings");

    expect(screen.getByRole("grid", { name: "Downloads" })).toBeTruthy();
    expect(lastView(shellCalls)).toBe("viewShown state:paused");
    expect((await engine.settingsGet())["storage.default_dir"]).toBe(settingsGet["storage.default_dir"]);
  });

  it("ends the flow with Try again once the engine takes the write", async () => {
    const { engine, runSetup } = await mountMainWindow(RERUN);
    const accept = engine.settingsPatch.bind(engine);
    engine.settingsPatch = () => Promise.reject(new Error("the disk is full"));
    runSetup();
    await settleReads();
    await press("Get started");
    await chooseFolder();
    await press("Done");
    engine.settingsPatch = accept;

    await pressAndBack("Try again");

    expect(screen.getByRole("grid", { name: "Downloads" })).toBeTruthy();
    expect((await engine.settingsGet())["storage.default_dir"]).toBe(CHOSEN);
  });

  it("goes to Start failed in place, and Restart engine returns to the flow", async () => {
    const connection = { kind: "drops", afterMs: 1_000, recoversOn: RECONNECT_DELAYS_MS.length + 1 } as const;
    const { runSetup } = await mountMainWindow({ ...RERUN, connection });
    runSetup();
    await settleReads();

    await vi.advanceTimersByTimeAsync(1_100 + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0));
    expect(screen.getByRole("heading", { level: 1, name: "Bitwire couldn't start the engine." })).toBeTruthy();
    expect(flow()).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
    await settleReads();

    expect(screen.getByRole("heading", { level: 1, name: "Welcome to Bitwire" })).toBeTruthy();
  });
});
