// Start failed is the shell's (#433): the main window and Settings over one
// fake shell show it together and leave it together, a window opened during
// it starts in it, and a restart pressed in one window is followed by both.

import { fireEvent, render, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { App } from "../App";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import type { ConnectionPlan } from "../preview/scenarioTypes";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createClientSettingsFor } from "../settings/apply";
import { SettingsWindow } from "../settings/SettingsWindow";
import { settleReads } from "../testing/user";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };
const CAUSE = "Another engine holds the data folder.";
const NOT_RUNNING = "The engine is not running.";

/** jsdom has no layout, so nothing resizes. */
class StillObserver {
  observe(): void {}
  disconnect(): void {}
}

type Window = ReturnType<typeof within>;

/** One shell and the windows opened over it. */
function shellOver(connection: ConnectionPlan) {
  vi.stubGlobal("ResizeObserver", StillObserver);
  localStorage.clear();
  const scenario = { ...SCENARIOS.all, connection };
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), connection);
  const open = async (window: "main" | "settings"): Promise<Window> => {
    const { shell } = createFakeShell({ desktop: scenario.desktop, leftOver: null, channel: CHANNEL, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
    const client = createClientSettingsFor(shell);
    const { container } = render(() => (window === "main" ? <App transport={transport} shell={shell} client={client} /> : <SettingsWindow transport={transport} shell={shell} client={client} />));
    await settleReads();
    return within(container);
  };
  return { open };
}

/** The main window's Start failed screen, with its cause; `null` when it does not show. */
const mainFailure = (main: Window): string | null => main.queryByText("Bitwire couldn't start the engine.")?.closest(".start-failed")?.textContent ?? null;
/** The cause Settings shows under its disconnected alert; `null` when it shows none. */
const settingsCause = (settings: Window, cause: string): string | null => (settings.queryByText(cause) === null ? null : cause);
const isSettingsDisconnected = (settings: Window): boolean => settings.queryByText("Settings are unavailable while the engine is disconnected.") !== null;

describe("Start failed in two windows over one shell (#433)", () => {
  it("shows in both at the shell's third failed start after the engine stopped, and goes from both when the engine connects", async () => {
    const app = shellOver({ kind: "drops", afterMs: 1_000 });
    const main = await app.open("main");
    const settings = await app.open("settings");
    await vi.advanceTimersByTimeAsync(1_000);

    // Each window tries 1 s after the stop, then the first again 2 s later: the third failed start.
    await vi.advanceTimersByTimeAsync(1_000 + 2_000);
    expect(mainFailure(main)).toContain(NOT_RUNNING);
    expect(settingsCause(settings, NOT_RUNNING)).toBe(NOT_RUNNING);

    fireEvent.click(main.getByRole("button", { name: "Restart engine" }));
    await settleReads();

    expect(mainFailure(main)).toBeNull();
    expect(isSettingsDisconnected(settings)).toBe(false);
  });

  it("is where a window opened during it starts, and no start is tried for it", async () => {
    const app = shellOver({ kind: "refused", cause: CAUSE, startsOn: 2 });
    const main = await app.open("main");

    const settings = await app.open("settings");

    expect(mainFailure(main)).toContain(CAUSE);
    expect(settingsCause(settings, CAUSE)).toBe(CAUSE);
  });

  it("goes from both windows when Restart engine is pressed in one", async () => {
    const app = shellOver({ kind: "refused", cause: CAUSE, startsOn: 2 });
    const main = await app.open("main");
    const settings = await app.open("settings");

    fireEvent.click(settings.getByRole("button", { name: "Restart engine" }));
    await settleReads();

    expect(mainFailure(main)).toBeNull();
    expect(isSettingsDisconnected(settings)).toBe(false);
  });

  it("follows a restart pressed in the other window to Start failed, with the shell's cause", async () => {
    const app = shellOver({ kind: "up", restartRefused: { cause: CAUSE } });
    const main = await app.open("main");
    const settings = await app.open("settings");
    fireEvent.click(settings.getByRole("button", { name: "Advanced" }));

    fireEvent.click(settings.getByRole("button", { name: "Restart engine" }));
    await settleReads();

    expect(mainFailure(main)).toContain(CAUSE);
    expect(settingsCause(settings, CAUSE)).toBe(CAUSE);
  });
});
