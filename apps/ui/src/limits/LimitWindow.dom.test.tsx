import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { FakeEngine } from "../preview/engine";
import { SCENARIOS, type ScenarioName } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { person } from "../testing/user";
import { LimitWindow } from "./LimitWindow";

const NOW = 1_800_000_000;

/** Lets the connection and the calls it makes settle; none waits on the clock. */
async function flush(): Promise<void> {
  for (let turn = 0; turn < 50; turn += 1) {
    await Promise.resolve();
  }
}

async function open(name: ScenarioName) {
  const engine = new FakeEngine(SCENARIOS[name], NOW);
  const transport = new FakeTransport(engine, SCENARIOS[name].connection, { after: () => undefined });
  const closed: string[] = [];
  const shell = { closeLimitWindow: () => Promise.resolve(void closed.push("closed")) } as unknown as Shell;
  render(() => <LimitWindow transport={transport} shell={shell} />);
  await flush();
  return { user: person(), engine, closed, field: screen.getByRole("textbox", { name: "Speed limit" }) };
}

describe("speed limit window", () => {
  it("opens on the field with the limit in effect, and Enter sets what was typed and closes", async () => {
    const { user, engine, closed, field } = await open("limit-custom");
    expect((field as HTMLInputElement).value).toBe("3");
    expect(document.activeElement).toBe(field);

    await user.clear(field);
    await user.type(field, "7{Enter}");
    await flush();

    expect((await engine.settingsGet())["limits.download"]).toBe("7MB");
    expect(closed).toEqual(["closed"]);
  });

  it("closes on Esc and sets nothing", async () => {
    const { user, engine, closed } = await open("limit-custom");

    await user.keyboard("{Escape}");

    expect(closed).toEqual(["closed"]);
    expect((await engine.settingsGet())["limits.download"]).toBe("3MB");
  });

  it("shows a refusal under the field, worded from the rule, and stays open", async () => {
    const { user, closed, field } = await open("limit-custom");

    await user.clear(field);
    await user.type(field, "0.0001{Enter}");
    await flush();

    const message = screen.getByText("Enter a speed from 1 KB/s to 100 GB/s.");
    expect(field.getAttribute("aria-describedby")).toBe(message.id);
    expect(closed).toEqual([]);
  });

  it("says the organization's policy sets the limit under the field, not the engine's text", async () => {
    const { user, closed, field } = await open("limit-policy");

    await user.clear(field);
    await user.type(field, "7{Enter}");
    await flush();

    const message = screen.getByText("Set by your organization's policy.");
    expect(field.getAttribute("aria-describedby")).toBe(message.id);
    expect(screen.queryByText(/takes precedence/)).toBeNull();
    expect(closed).toEqual([]);
  });

  it("words a variable that fixes the limit from its layer, not the engine's text", async () => {
    const { user, field } = await open("limit-fixed");

    await user.clear(field);
    await user.type(field, "7{Enter}");
    await flush();

    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect(screen.getByText(/BITWIRE_LIMITS_DOWNLOAD/)).toBeDefined();
  });

  it("reaches every control with Tab, in reading order", async () => {
    const { user } = await open("limit-custom");
    const names: string[] = [];

    for (let press = 0; press < 3; press += 1) {
      await user.tab();
      names.push(document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "");
    }

    expect(names).toEqual(["Unit", "Cancel", "Set limit"]);
  });
});
