// Settings → General's Run setup again (FEATURES F-5.1): a button that asks
// the shell to run the welcome flow again, where a shell can.

import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { FakeEngine } from "../preview/engine";
import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import { type Scenario, SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { person, settleReads } from "../testing/user";
import { wholeText } from "../testing/wholeText";
import { createClientSettingsFor } from "./apply";
import { SettingsWindow } from "./SettingsWindow";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };

async function open(change: (shell: Shell) => Shell = (shell) => shell, scenario: Scenario = SCENARIOS.all, channel: typeof CHANNEL = CHANNEL) {
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
  const calls: string[] = [];
  const made = createFakeShell({ desktop: scenario.desktop, leftOver: null, channel, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, calls);
  const shell = change(made.shell);
  render(() => {
    const client = createClientSettingsFor(shell);
    return <SettingsWindow transport={transport} shell={shell} client={client} />;
  });
  await settleReads();
  return calls;
}

describe("Settings → General's Run setup again", () => {
  it("is a button on the last row of General that asks the shell once", async () => {
    const calls = await open();

    const rows = [...document.querySelectorAll(".setting-label")].map((label) => label.textContent);
    expect(rows.at(-1)).toBe("Run setup again");
    await person().click(screen.getByRole("button", { name: "Run setup again" }));

    expect(calls.filter((call) => call === "runSetupAgain")).toHaveLength(1);
  });

  it("is left out where the shell cannot run the flow", async () => {
    await open(({ runSetupAgain: _absent, ...shell }) => shell);

    expect(screen.queryByRole("button", { name: "Run setup again" })).toBeNull();
    await person().type(screen.getByRole("searchbox", { name: "Search settings" }), "setup");
    expect(screen.getByText(/No settings for/)).toBeTruthy();
  });

  it("is found by searching for it", async () => {
    await open();

    await person().type(screen.getByRole("searchbox", { name: "Search settings" }), "setup again");

    expect(screen.getByRole("button", { name: "Run setup again" })).toBeTruthy();
  });

  it("says why the shell could not, under the button", async () => {
    await open((shell) => ({ ...shell, runSetupAgain: () => Promise.reject(new Error("no window.")) }));

    await person().click(screen.getByRole("button", { name: "Run setup again" }));
    await settleReads();

    expect(screen.getByText(wholeText("Bitwire couldn't open setup: no window."))).toBeTruthy();
  });

  it("keeps an earlier refusal from hiding the line that Start failed brings", async () => {
    const connection = { kind: "drops", afterMs: 1_000, recoversOn: RECONNECT_DELAYS_MS.length + 1 } as const;
    await open((shell) => ({ ...shell, runSetupAgain: () => Promise.reject(new Error("no window.")) }), { ...SCENARIOS.all, connection });
    await person().click(screen.getByRole("button", { name: "Run setup again" }));
    await settleReads();
    expect(screen.queryByText(wholeText(/Bitwire couldn't open setup/))).toBeTruthy();

    await vi.advanceTimersByTimeAsync(1_100 + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0));

    expect(screen.getByText("Restart the engine first, then run setup again.")).toBeTruthy();
    expect(screen.queryByText(wholeText(/Bitwire couldn't open setup/))).toBeNull();
  });

  it("says to restart the engine first while Start failed shows, and goes when the engine answers", async () => {
    const connection = { kind: "drops", afterMs: 1_000, recoversOn: RECONNECT_DELAYS_MS.length + 1 } as const;
    const calls = await open((shell) => shell, { ...SCENARIOS.all, connection });
    const say = () => screen.queryByText("Restart the engine first, then run setup again.");
    expect(say()).toBeNull();

    await vi.advanceTimersByTimeAsync(1_100 + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0));
    expect(say()).toBeTruthy();
    await person().click(screen.getByRole("button", { name: "Run setup again" }));
    expect(calls).not.toContain("runSetupAgain");
    fireEvent.click(screen.getAllByRole("button", { name: "Restart engine" })[0] as HTMLElement);
    await settleReads();

    expect(say()).toBeNull();
  });

  it("clears the line the main window's refusal brought once the engine returns (#433)", async () => {
    const heard: ((event: Event) => void)[] = [];
    const channel = { ...CHANNEL, addEventListener: (_type: string, listener: (event: Event) => void) => void heard.push(listener) };
    const connection = { kind: "drops", afterMs: 1_000, recoversOn: 1 } as const;
    await open((shell) => shell, { ...SCENARIOS.all, connection }, channel as typeof CHANNEL);
    const say = () => screen.queryByText("Restart the engine first, then run setup again.");
    heard.forEach((listener) => listener(new MessageEvent("message", { data: "setup-refused" })));
    await settleReads();
    expect(say()).toBeTruthy();

    await vi.advanceTimersByTimeAsync(1_000 + (RECONNECT_DELAYS_MS[0] ?? 0));
    await settleReads();

    expect(screen.getByRole("button", { name: "Run setup again" })).toBeTruthy();
    expect(say()).toBeNull();
  });
});
