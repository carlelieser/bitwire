import { render, screen } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { person } from "../testing/user";
import { createEngineSettings } from "./engine";
import { ChoiceSetting, EngineSwitchSetting, FolderSetting, NumberSetting } from "./EngineFields";

const NOW = 1_800_000_000;
const flush = () => vi.advanceTimersByTimeAsync(0);
const LOCKED_NOTE = "Set by your organization's policy.";

async function open() {
  const engine = new FakeEngine(SCENARIOS["policy-locked"], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
  await flush();
  render(() => (
    <>
      <NumberSetting engine={settings} setting="connections.per_job" label="Connections per download" min={1} max={32} />
      <NumberSetting engine={settings} setting="retry.max_attempts" label="Retries per source" min={1} max={100} />
      <EngineSwitchSetting engine={settings} setting="update.check" label="Check for updates" />
      <ChoiceSetting engine={settings} setting="update.channel" label="Update channel" options={() => [{ value: "stable", label: "Stable" }]} />
      <FolderSetting engine={settings} label="Download folder" chooseFolder={() => Promise.resolve(null)} />
    </>
  ));
  return { user: person(), engine };
}

describe("a setting the managed policy locks", () => {
  it("is disabled, with the policy's note under it, and one nobody locks is not", async () => {
    await open();

    expect((screen.getByLabelText("Connections per download") as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole("switch", { name: "Check for updates" }) as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByLabelText("Download folder") as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Choose…" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getAllByText(LOCKED_NOTE)).toHaveLength(4);
    expect((screen.getByLabelText("Retries per source") as HTMLInputElement).disabled).toBe(false);
  });

  it("cannot be switched by keyboard, and the engine is never asked", async () => {
    const { user, engine } = await open();
    const patch = vi.spyOn(engine, "settingsPatch");
    const toggle = screen.getByRole("switch", { name: "Check for updates" });

    toggle.focus();
    await user.keyboard(" ");
    await flush();

    expect((toggle as HTMLInputElement).checked).toBe(false);
    expect(patch).not.toHaveBeenCalled();
  });
});
