// Settings → General's Run setup again (FEATURES F-5.1): a button that asks
// the shell to run the welcome flow again, where a shell can.

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { person, settleReads } from "../testing/user";
import { createClientSettingsFor } from "./apply";
import { SettingsWindow } from "./SettingsWindow";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };

async function open(change: (shell: Shell) => Shell = (shell) => shell) {
  const scenario = SCENARIOS.all;
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
  const calls: string[] = [];
  const made = createFakeShell({ desktop: scenario.desktop, leftOver: null, channel: CHANNEL, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, calls);
  const shell = change(made.shell);
  render(() => <SettingsWindow transport={transport} shell={shell} client={createClientSettingsFor(shell)} />);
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
    await open((shell) => ({ ...shell, runSetupAgain: () => Promise.reject(new Error("Bitwire can't open the setup: no window.")) }));

    await person().click(screen.getByRole("button", { name: "Run setup again" }));
    await settleReads();

    expect(screen.getByText("Bitwire can't open the setup: no window.")).toBeTruthy();
  });
});
