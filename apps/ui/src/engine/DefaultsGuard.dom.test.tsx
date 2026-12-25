// Start with default settings over one fake shell shared by two windows
// (#462): pressed after another window started the engine, the settings are
// kept, the window joins, and a toast says why; pressed on the failed start
// still shown, the engine starts without them.

import { fireEvent, render, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";

import { App } from "../App";
import { toasts } from "../components";
import { plain } from "../i18n";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import type { ConnectionPlan } from "../preview/scenarioTypes";
import { createFakeShell, type ShellCalls } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createClientSettingsFor } from "../settings/apply";
import { SettingsWindow } from "../settings/SettingsWindow";
import { settleReads } from "../testing/user";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };
const CAUSE = "config.toml line 4: unknown key.";
const KEPT = "Bitwire's engine was started from another window, so your settings were kept.";

/** jsdom has no layout, so nothing resizes. */
class StillObserver {
  observe(): void {}
  disconnect(): void {}
}

type Window = ReturnType<typeof within>;

/** The main window and Settings over one shell and the engine connection they share. */
async function twoWindows(connection: ConnectionPlan): Promise<{ main: Window; settings: Window; calls: ShellCalls }> {
  vi.stubGlobal("ResizeObserver", StillObserver);
  localStorage.clear();
  const scenario = { ...SCENARIOS.all, connection };
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), connection);
  const calls: ShellCalls = [];
  const open = async (window: "main" | "settings"): Promise<Window> => {
    const deps = { desktop: scenario.desktop, leftOver: null, channel: CHANNEL, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined };
    const { shell } = createFakeShell({ ...deps, startWithDefaultSettings: (seen) => transport.startWithDefaultSettings(seen) }, calls);
    const client = createClientSettingsFor(shell);
    const { container } = render(() => (window === "main" ? <App transport={transport} shell={shell} client={client} /> : <SettingsWindow transport={transport} shell={shell} client={client} />));
    await settleReads();
    return within(container);
  };
  return { main: await open("main"), settings: await open("settings"), calls };
}

const isStartFailed = (main: Window): boolean => main.queryByText("Bitwire couldn't start the engine.") !== null;
const isSettingsDisconnected = (settings: Window): boolean => settings.queryByText("Settings are unavailable while the engine is disconnected.") !== null;

afterEach(() => [...toasts.items].forEach((toast) => toasts.dismiss(toast.id)));

describe("Start with default settings in one of two windows (#462)", () => {
  it("keeps the settings when another window started the engine first, joins it, and says so in a toast with no action", async () => {
    const { main, settings, calls } = await twoWindows({ kind: "refused", cause: CAUSE, reason: "invalidConfiguration", startedElsewhere: true });

    fireEvent.click(main.getByRole("button", { name: "Start with default settings" }));
    await settleReads();

    expect(toasts.items.map((toast) => [plain(toast.message), toast.action])).toEqual([[KEPT, undefined]]);
    expect(main.getByText(KEPT)).toBeTruthy();
    expect(calls).toContain("startWithDefaultSettings 0");
    expect(isStartFailed(main)).toBe(false);
    expect(isSettingsDisconnected(settings)).toBe(false);
  });

  it("starts without the settings when the failed start shown is still the shell's", async () => {
    const { main, settings } = await twoWindows({ kind: "refused", cause: CAUSE, reason: "invalidConfiguration" });

    fireEvent.click(main.getByRole("button", { name: "Start with default settings" }));
    await settleReads();

    expect(isStartFailed(main)).toBe(false);
    expect(isSettingsDisconnected(settings)).toBe(false);
    expect(toasts.items.map((toast) => [plain(toast.message), toast.action?.label])).toEqual([["Started with default settings. Your previous settings were saved as config.toml.broken-2026-12-21.", "Reveal"]]);
  });
});
