// Settings → General while the engine reads a settings file others may
// read and couldn't make private (P-139): a warning at the top, the file
// in full and the engine's reason as values, and no action.

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { FakeEngine } from "../preview/engine";
import { type Scenario, SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { settleReads } from "../testing/user";
import { createClientSettingsFor } from "./apply";
import { SettingsWindow } from "./SettingsWindow";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };
const FILE = "/Users/preview/Library/Application Support/Bitwire/config.toml";

async function open(scenario: Scenario) {
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
  const made = createFakeShell({ desktop: scenario.desktop, leftOver: null, channel: CHANNEL, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
  render(() => {
    const client = createClientSettingsFor(made.shell);
    return <SettingsWindow transport={transport} shell={made.shell} client={client} />;
  });
  await settleReads();
}

/** The warning alert at the top of the General section, if any. */
function warning(): Element | null {
  const section = document.querySelector(".settings-section");
  const first = section?.querySelector(".bw-inline-alert");
  return first?.getAttribute("data-severity") === "warning" ? first : null;
}

describe("Settings → General's settings file warning", () => {
  it("names the file in full and the engine's reason at the top of General, with no action", async () => {
    await open(SCENARIOS["settings-config-not-private"]);

    const alert = warning();
    expect(alert?.textContent).toBe(
      `Other people on this computer can read Bitwire's settings file, ${FILE}, and Bitwire couldn't make it private: Operation not permitted (os error 1). Have its permissions set so only your account can read it.`,
    );
    expect([...(alert?.querySelectorAll(".bw-value, bdi") ?? [])].map((value) => value.textContent)).toEqual([FILE, "Operation not permitted (os error 1)"]);
    expect(alert?.querySelector("button")).toBeNull();
  });

  it("ends its first sentence at private with no reason", async () => {
    await open(SCENARIOS["settings-config-not-private-no-reason"]);

    expect(warning()?.textContent).toBe(`Other people on this computer can read Bitwire's settings file, ${FILE}, and Bitwire couldn't make it private. Have its permissions set so only your account can read it.`);
  });

  it("is not there while the file is private", async () => {
    await open(SCENARIOS.all);

    expect(warning()).toBeNull();
    expect(screen.queryByText(/can read Bitwire's settings file/)).toBeNull();
  });
});
