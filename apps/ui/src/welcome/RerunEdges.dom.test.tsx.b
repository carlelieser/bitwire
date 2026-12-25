// The flow run again at awkward moments, and what it keeps (P-115, as amended):
// however it ends, the main window comes back to the view, selection and search
// it had; Start failed drops it; a request held before the window knows
// whether a first run is due runs only if the settings were read.

import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createClientSettingsFor } from "../settings/apply";
import { SettingsWindow } from "../settings/SettingsWindow";
import { type Channel, mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { CHOSEN, chooseFolder } from "../testing/welcomeFlow";

const RERUN = SCENARIOS["welcome-rerun"];
const STORED_VIEW = () => localStorage.setItem("sidebar-view", "state:paused");
const grid = () => screen.getByRole("grid", { name: "Downloads" });
const rows = () => within(grid()).getAllByRole("row").slice(1);
const selectedRows = () => rows().filter((row) => row.getAttribute("aria-selected") === "true");
const searchField = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const welcome = () => screen.queryByRole("heading", { name: "Welcome to Bitwire" });
const lastView = (calls: string[]) => calls.filter((call) => call.startsWith("viewShown ")).at(-1);
const press = async (name: string) => {
  await person().click(screen.getByRole("button", { name }));
  await settleReads();
  await redrawn();
};
const WHILE_FAILING = 1_100 + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0);
const FAILING = { kind: "drops", afterMs: 1_000, recoversOn: RECONNECT_DELAYS_MS.length + 1 } as const;

/** A search and a selection on Paused, which the window should have again after. */
async function searchedAndSelected() {
  await person().type(searchField(), "paused-d");
  await settleReads();
  await redrawn();
  await person().click(rows()[0] as HTMLElement);
  return selectedRows().map((row) => row.textContent);
}

/** The channel as each of two windows has it: what one posts the other hears, a beat later, as a BroadcastChannel does. */
function twoWindows(): [Channel, Channel] {
  const heard: [Set<(event: Event) => void>, Set<(event: Event) => void>] = [new Set(), new Set()];
  const side = (own: 0 | 1): Channel => ({
    postMessage: (data) => data !== "client-settings" && queueMicrotask(() => heard[own === 0 ? 1 : 0].forEach((listener) => listener({ data } as MessageEvent))),
    addEventListener: (_type, listener) => void heard[own].add(listener),
    removeEventListener: (_type, listener) => void heard[own].delete(listener),
  });
  return [side(0), side(1)];
}

describe("a re-run, however it ends", () => {
  it("returns to the view, selection and search it had when it saves", async () => {
    const window = await mountMainWindow(RERUN, STORED_VIEW);
    const before = await searchedAndSelected();
    window.runSetup();
    await settleReads();
    await press("Get started");
    await chooseFolder();

    await press("Done");

    expect((await window.engine.settingsGet())["storage.default_dir"]).toBe(CHOSEN);
    expect(lastView(window.shellCalls)).toBe("viewShown state:paused");
    expect(searchField().value).toBe("paused-d");
    expect(selectedRows().map((row) => row.textContent)).toEqual(before);
  });

  it("is dropped by Start failed: Restart engine keeps the view, selection and search and writes nothing", async () => {
    const window = await mountMainWindow({ ...RERUN, connection: FAILING }, STORED_VIEW);
    const before = await searchedAndSelected();
    const patch = vi.spyOn(window.engine, "settingsPatch");
    window.runSetup();
    await settleReads();
    await vi.advanceTimersByTimeAsync(WHILE_FAILING);
    expect(screen.getByRole("heading", { level: 1, name: "Bitwire couldn't start the engine." })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
    await settleReads();
    await redrawn();

    expect(welcome()).toBeNull();
    expect(patch).not.toHaveBeenCalled();
    expect(lastView(window.shellCalls)).toBe("viewShown state:paused");
    expect(searchField().value).toBe("paused-d");
    expect(selectedRows().map((row) => row.textContent)).toEqual(before);
  });
});

describe("the selection after a reconnect", () => {
  it("does not come back with a download that was removed and restored while the list was away", async () => {
    const { engine, reconnect } = await mountMainWindow(RERUN, STORED_VIEW);
    await person().click(rows()[1] as HTMLElement);
    const name = selectedRows()[0]?.textContent ?? "";
    const job = (await engine.jobList({ limit: 50 })).jobs.find((entry) => name.includes(entry.name));
    const removal = await engine.jobRemove({ ids: [job?.id ?? ""], deleteData: false });
    await reconnect();
    await redrawn();

    await engine.jobRestore({ undo: removal.undo ?? "" });
    await redrawn();

    const back = rows().find((row) => row.textContent === name);
    expect(back).toBeTruthy();
    expect(back?.getAttribute("aria-selected")).not.toBe("true");
  });

  it("acts on nothing while the list has not loaded again", async () => {
    const { engine, reconnect } = await mountMainWindow(RERUN, STORED_VIEW);
    await person().click(rows()[1] as HTMLElement);
    const remove = vi.spyOn(engine, "jobRemove");
    engine.jobList = () => new Promise(() => undefined);

    await reconnect();
    await redrawn();
    await person().keyboard("{Delete}{Enter}");
    await settleReads();

    expect(remove).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("a request held before the main window knows whether a first run is due", () => {
  it("is dropped when the settings could not be read", async () => {
    let fail = () => undefined as void;
    const { runSetup } = await mountMainWindow(RERUN, (engine) => {
      engine.settingsGet = () => new Promise((_resolve, reject) => (fail = () => reject(new Error("no settings"))));
    });
    runSetup();

    fail();
    await settleReads();
    await redrawn();

    expect(welcome()).toBeNull();
    expect(grid()).toBeTruthy();
  });

  it("gives way to a first run, and the flow does not show again once that ends", async () => {
    let release = () => undefined as void;
    const { runSetup } = await mountMainWindow(SCENARIOS.welcome, (engine) => {
      const read = engine.settingsGet.bind(engine);
      engine.settingsGet = () => new Promise((resolve) => (release = () => void resolve(read())));
    });
    runSetup();
    release();
    await settleReads();

    await press("Skip setup");

    expect(welcome()).toBeNull();
    expect(document.querySelector(".window")).not.toBeNull();
  });
});

describe("a request for a download during a re-run", () => {
  it("is carried out when the flow ends, and not before", async () => {
    const { engine, runSetup, showJob } = await mountMainWindow(RERUN);
    const [job] = (await engine.jobList({ limit: 1 })).jobs;
    const list = vi.spyOn(engine, "jobList");
    runSetup();
    await settleReads();

    showJob(job?.id ?? "");
    await settleReads();
    expect(list).not.toHaveBeenCalledWith(expect.objectContaining({ ids: [job?.id] }));
    await press("Skip setup");

    expect(list).toHaveBeenCalledWith(expect.objectContaining({ ids: [job?.id] }));
  });
});

describe("Run setup again with the main window showing Start failed", () => {
  it("is refused there and says to restart the engine first in the settings window", async () => {
    const [mainSide, settingsSide] = twoWindows();
    await mountMainWindow({ ...RERUN, connection: FAILING }, undefined, mainSide);
    console.log("A");
    await vi.advanceTimersByTimeAsync(WHILE_FAILING);
    console.log("B");
    const engine = new FakeEngine(RERUN, 1_800_000_000);
    const { shell } = createFakeShell({ desktop: RERUN.desktop, leftOver: null, channel: settingsSide, addText: "", updateResult: RERUN.updateResult, openSettings: () => undefined }, []);
    const settings = render(() => <SettingsWindow transport={new FakeTransport(engine, RERUN.connection)} shell={shell} client={createClientSettingsFor(shell)} />);
    console.log("C");
    await settleReads();
    console.log("D");
    const line = () => within(settings.container).queryByText("Restart the engine first, then run setup again.");
    expect(line()).toBeNull();

    require("node:fs").appendFileSync("/private/tmp/claude-501/s/393155029821/scratchpad/bus.log", "before click\n");
    const button = within(settings.container).getByRole("button", { name: "Run setup again" });
    require("node:fs").appendFileSync("/private/tmp/claude-501/s/393155029821/scratchpad/bus.log", "got button\n");
    button.click();
    require("node:fs").appendFileSync("/private/tmp/claude-501/s/393155029821/scratchpad/bus.log", "clicked\n");
    await settleReads();
    require("node:fs").appendFileSync("/private/tmp/claude-501/s/393155029821/scratchpad/bus.log", "settled\n");

    expect(line()).toBeTruthy();
    expect(welcome()).toBeNull();
  });
});
