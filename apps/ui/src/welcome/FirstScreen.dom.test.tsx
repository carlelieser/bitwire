import { screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";

import { toasts } from "../components";
import { SLOW_AFTER_MS, STARTING_AFTER_MS } from "../engine/connection";
import { SCENARIOS } from "../preview/scenario";
import { firstRunSettings } from "../preview/welcomeSettings";
import { mountMainWindow, mountMainWindowConnecting } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { MISSING_MARK_WARNING } from "./gate";
import { SET_UP_ELSEWHERE } from "./beforeWindow";

const welcome = () => screen.queryByRole("heading", { name: "Welcome to Bitwire" });
const isWindowShown = () => document.querySelector(".window:not([aria-busy])") !== null;

afterEach(() => {
  vi.restoreAllMocks();
  [...toasts.items].forEach((toast) => toasts.dismiss(toast.id));
});

describe("the engine connection, before the window's content", () => {
  it("says the engine is starting after 300 ms, and taking longer after 10 s, over the skeleton", async () => {
    await mountMainWindowConnecting();
    expect(screen.queryByText("Starting engine…")).toBeNull();

    await vi.advanceTimersByTimeAsync(STARTING_AFTER_MS + 100);
    expect(screen.getByText("Starting engine…")).toBeTruthy();
    expect(screen.getByText("Connecting…")).toBeTruthy();

    await vi.advanceTimersByTimeAsync(SLOW_AFTER_MS);
    expect(screen.getByText("The engine is taking longer than usual.")).toBeTruthy();
    expect(document.querySelector(".window[aria-busy='true']")).not.toBeNull();
  });

  it("says the engine stopped, with Restart engine, over the flow", async () => {
    await mountMainWindow({ ...SCENARIOS.welcome, connection: { kind: "drops", afterMs: 3_000 } });
    expect(welcome()).not.toBeNull();

    await vi.advanceTimersByTimeAsync(3_100);

    expect(welcome()).not.toBeNull();
    expect(screen.getByText("Engine stopped. Reconnecting…")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Restart engine" })).toBeTruthy();
  });
});

describe("the gate when the answer does not come", () => {
  it("shows the window when the engine stops before the settings are read, and keeps it when the engine returns", async () => {
    await mountMainWindow({ ...SCENARIOS.welcome, connection: { kind: "drops", afterMs: 1_000, recoversOn: 1 } }, (engine) => {
      engine.settingsGet = () => new Promise(() => undefined);
    });
    expect(document.querySelector(".window[aria-busy='true']")).not.toBeNull();

    await vi.advanceTimersByTimeAsync(1_100);
    expect(isWindowShown()).toBe(true);

    await vi.advanceTimersByTimeAsync(60_000);
    expect(welcome()).toBeNull();
    expect(isWindowShown()).toBe(true);
  });

  it("counts a view without the mark as set up, with one warning", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const { "welcome.version": _mark, ...withoutMark } = firstRunSettings();

    await mountMainWindow({ ...SCENARIOS.welcome, settings: () => withoutMark as ReturnType<typeof firstRunSettings> });

    expect(welcome()).toBeNull();
    expect(isWindowShown()).toBe(true);
    expect(warn.mock.calls.filter(([message]) => message === MISSING_MARK_WARNING)).toHaveLength(1);
  });
});

describe("a mark the settings report as fixed", () => {
  it("at the current version gives no flow", async () => {
    const settings = () => ({ ...firstRunSettings(), "welcome.version": 1, sources: { ...firstRunSettings().sources, "welcome.version": { layer: "policy" as const } } });

    await mountMainWindow({ ...SCENARIOS.welcome, settings });

    expect(welcome()).toBeNull();
    expect(isWindowShown()).toBe(true);
  });

  it("below it shows the flow, and Done closes it for the run with no write of the mark", async () => {
    const { engine } = await mountMainWindow(SCENARIOS["welcome-fixed"]);
    const patch = vi.spyOn(engine, "settingsPatch");
    expect(welcome()).not.toBeNull();

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(patch).not.toHaveBeenCalled();
    expect(welcome()).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(isWindowShown()).toBe(true);
  });
});

describe("leaving the flow", () => {
  it("Open Bitwire anyway shows the main window, writes nothing, and the flow is still due", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.welcome, (fake) => {
      fake.settingsPatch = () => Promise.reject(new Error("the settings are read-only"));
    });
    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    await person().click(screen.getByRole("button", { name: "Open Bitwire anyway" }));
    await settleReads();

    expect(welcome()).toBeNull();
    expect(isWindowShown()).toBe(true);
    expect((await engine.settingsGet())["welcome.version"]).toBe(0);
  });

  it("moves focus to the main window's landmark after Skip setup", async () => {
    await mountMainWindow(SCENARIOS.welcome);

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(document.activeElement).toBe(document.querySelector("main.content"));
  });

  it("closes to the main window, saving nothing, with a toast, when another client sets the mark", async () => {
    const { engine } = await mountMainWindow(SCENARIOS.welcome);
    await person().click(screen.getByRole("button", { name: "Get started" }));
    await person().click(screen.getByRole("button", { name: "Choose…" }));

    await engine.settingsPatch({ "welcome.version": 1 });
    await settleReads();

    expect(welcome()).toBeNull();
    expect(isWindowShown()).toBe(true);
    expect(screen.getByText(SET_UP_ELSEWHERE)).toBeTruthy();
    expect((await engine.settingsGet())["storage.default_dir"]).toBe("/Users/preview/Downloads");
    expect(document.activeElement).toBe(document.querySelector("main.content"));
  });

  it("shows no such toast when the flow itself finishes", async () => {
    await mountMainWindow(SCENARIOS.welcome);

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(screen.queryByText(SET_UP_ELSEWHERE)).toBeNull();
  });
});

describe("a request for the add dialog during the flow", () => {
  it("opens the dialog after the flow", async () => {
    const { showAdd } = await mountMainWindow(SCENARIOS.welcome);
    showAdd();
    expect(screen.queryByText("Add downloads")).toBeNull();

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(screen.getByText("Add downloads")).toBeTruthy();
  });

  it("opens nothing after the flow when none was made", async () => {
    await mountMainWindow(SCENARIOS.welcome);

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(screen.queryByText("Add downloads")).toBeNull();
  });
});
