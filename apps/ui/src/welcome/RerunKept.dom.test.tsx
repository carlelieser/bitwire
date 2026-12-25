// What the window keeps across a re-run, a reconnect and Start failed, and
// what a request for the re-run does at an awkward moment (P-115).

import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import type { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createClientSettingsFor } from "../settings/apply";
import { SettingsWindow } from "../settings/SettingsWindow";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { CHOSEN } from "../testing/welcomeFlow";

const RERUN = SCENARIOS["welcome-rerun"];
const STORED_VIEW = () => localStorage.setItem("sidebar-view", "state:paused");
const grid = () => screen.getByRole("grid", { name: "Downloads" });
const rows = () => within(grid()).getAllByRole("row").slice(1);
const selectedRows = () => rows().filter((row) => row.getAttribute("aria-selected") === "true");
const searchField = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const press = async (name: string) => {
  await person().click(screen.getByRole("button", { name }));
  await settleReads();
  await redrawn();
};
const welcome = () => screen.queryByRole("heading", { name: "Welcome to Bitwire" });
const lastView = (calls: string[]) => calls.filter((call) => call.startsWith("viewShown ")).at(-1);
/** The three automatic reconnects fail, and the person's Restart engine, the fourth try, answers. */
const FAILING = { kind: "drops", afterMs: 1_000, recoversOn: RECONNECT_DELAYS_MS.length + 1 } as const;
const startFailed = async () => {
  await vi.advanceTimersByTimeAsync(1_100 + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0));
  expect(screen.getByRole("heading", { level: 1, name: "Bitwire couldn't start the engine." })).toBeTruthy();
};

describe("the search and the selection across the flow, run again", () => {
  it("come back together", async () => {
    const { runSetup } = await mountMainWindow(RERUN, STORED_VIEW);
    await person().type(searchField(), "paused-d");
    await settleReads();
    await redrawn();
    await person().click(rows()[0] as HTMLElement);
    const before = selectedRows().map((row) => row.textContent);
    expect(before).toHaveLength(1);
    runSetup();
    await settleReads();

    await press("Skip setup");

    expect(searchField().value).toBe("paused-d");
    expect(selectedRows().map((row) => row.textContent)).toEqual(before);
  });
});

describe("the search and the selection across a reconnect and Start failed", () => {
  it("survive a reconnect", async () => {
    const { reconnect } = await mountMainWindow(RERUN, STORED_VIEW);
    await person().click(rows()[1] as HTMLElement);
    const before = selectedRows().map((row) => row.textContent);

    await reconnect();
    await redrawn();

    expect(selectedRows().map((row) => row.textContent)).toEqual(before);
  });

  it("lose a selected download that no longer exists once the list loads", async () => {
    const { reconnect, engine } = await mountMainWindow(RERUN, STORED_VIEW);
    await person().click(rows()[1] as HTMLElement);
    const gone = (await engine.jobList({ limit: 50 })).jobs.find((job) => selectedRows()[0]?.textContent?.startsWith(job.name));
    await engine.jobRemove({ ids: [gone?.id ?? ""] });

    await reconnect();
    await redrawn();

    expect(selectedRows()).toHaveLength(0);
  });

  it("survive Start failed and Restart engine", async () => {
    await mountMainWindow({ ...RERUN, connection: FAILING }, STORED_VIEW);
    await person().click(rows()[1] as HTMLElement);
    const before = selectedRows().map((row) => row.textContent);
    expect(before).toHaveLength(1);
    await startFailed();
    fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
    await settleReads();
    await redrawn();

    expect(selectedRows().map((row) => row.textContent)).toEqual(before);
  });
});

describe("the flow, run again, after Start failed and Restart engine", () => {
  it("comes back as a re-run, and ending it returns to the earlier view and selection with nothing written", async () => {
    const { runSetup, shellCalls, engine } = await mountMainWindow({ ...RERUN, connection: FAILING }, STORED_VIEW);
    await person().click(rows()[1] as HTMLElement);
    const before = selectedRows().map((row) => row.textContent);
    const patch = vi.spyOn(engine, "settingsPatch");
    runSetup();
    await settleReads();
    await startFailed();
    fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
    await settleReads();
    expect(welcome()).not.toBeNull();

    await press("Skip setup");

    expect(patch).not.toHaveBeenCalled();
    expect(lastView(shellCalls)).toBe("viewShown state:paused");
    expect(selectedRows().map((row) => row.textContent)).toEqual(before);
  });
});

describe("a request to run the flow again", () => {
  it("made while the window is still reading whether a first run is due is held, and runs once it is read", async () => {
    let release = () => undefined as void;
    const { runSetup } = await mountMainWindow(RERUN, (engine: FakeEngine) => {
      const read = engine.settingsGet.bind(engine);
      engine.settingsGet = () => new Promise((resolve) => (release = () => void resolve(read())));
    });
    runSetup();
    await settleReads();
    expect(welcome()).toBeNull();

    release();
    await settleReads();

    expect(welcome()).not.toBeNull();
  });

  it("made while a first run is due gives way to it: the first run still writes the mark", async () => {
    let release = () => undefined as void;
    const { runSetup, engine } = await mountMainWindow(SCENARIOS.welcome, (fake: FakeEngine) => {
      const read = fake.settingsGet.bind(fake);
      fake.settingsGet = () => new Promise((resolve) => (release = () => void resolve(read())));
    });
    const patch = vi.spyOn(engine, "settingsPatch");
    runSetup();
    release();
    await settleReads();

    await press("Skip setup");

    expect(patch.mock.calls).toEqual([[{ "welcome.version": 1 }]]);
  });

  it("made while Start failed shows opens nothing, now or after Restart engine", async () => {
    const { runSetup } = await mountMainWindow({ ...RERUN, connection: FAILING });
    await vi.advanceTimersByTimeAsync(1_100 + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0));

    runSetup();
    fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
    await settleReads();
    await redrawn();

    expect(welcome()).toBeNull();
    expect(grid()).toBeTruthy();
  });

  it("leaves Add held until the flow ends", async () => {
    const { runSetup, showAdd } = await mountMainWindow(RERUN);
    runSetup();
    await settleReads();
    showAdd();
    expect(screen.queryByText("Add downloads")).toBeNull();

    await press("Skip setup");

    expect(screen.getByText("Add downloads")).toBeTruthy();
  });
});

describe("Settings, open behind the flow run again", () => {
  it("shows the folder the flow saved", async () => {
    const { engine, runSetup } = await mountMainWindow(RERUN);
    const settingsTransport = new FakeTransport(engine, RERUN.connection);
    const { shell } = createFakeShell({ desktop: RERUN.desktop, leftOver: null, channel: { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined }, addText: "", updateResult: RERUN.updateResult, openSettings: () => undefined }, []);
    const settings = render(() => <SettingsWindow transport={settingsTransport} shell={shell} client={createClientSettingsFor(shell)} />);
    await settleReads();
    runSetup();
    await settleReads();
    await person().click(screen.getByRole("button", { name: "Get started" }));
    await settleReads();
    await person().click(within(document.querySelector(".welcome") as HTMLElement).getByRole("button", { name: "Choose…" }));

    await press("Done");

    expect((within(settings.container).getByLabelText("Download folder") as HTMLInputElement).value).toBe(CHOSEN);
  });
});
