import { render, screen, within } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import type { EngineConnection } from "../engine/session";
import { FakeEngine } from "../preview/engine";
import { type ScenarioName, SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { person } from "../testing/user";
import { SECTIONS } from "./catalog";
import { createClientSettings } from "./client";
import { createEngineSettings } from "./engine";
import { SectionContent } from "./SectionContent";

const NOW = 1_800_000_000;
const LABEL = "When a file already exists";
const flush = () => vi.advanceTimersByTimeAsync(0);

async function open(scenario: ScenarioName) {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const settings = createRoot(() => createEngineSettings(api, transport, () => true));
  const client = createRoot(() => createClientSettings({ storage: localStorage, announce: () => undefined }));
  const section = SECTIONS.find((candidate) => candidate.id === "downloads");
  if (section === undefined) {
    throw new Error("The settings catalog has no Downloads section.");
  }
  const connection = { isConnected: () => true } as unknown as EngineConnection;
  await flush();
  render(() => <SectionContent api={api} engine={settings} client={client} shell={{} as Shell} connection={connection} dataDir={undefined} section={section} />);
  await flush();
  return { user: person(), engine };
}

const trigger = () => screen.getByRole("button", { name: new RegExp(`^${LABEL}`) });

describe("the file-conflict setting", () => {
  it("shows the engine's value and offers every policy the engine accepts, picked by pointer", async () => {
    const { user, engine } = await open("all");
    expect(trigger().textContent).toContain("Rename");

    await user.click(trigger());
    const names = within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.textContent);
    await user.click(screen.getByRole("option", { name: "Overwrite" }));
    await flush();

    expect(names).toEqual(["Rename", "Overwrite", "Skip", "Fail"]);
    expect((await engine.settingsGet())["storage.conflict"]).toBe("overwrite");
    expect(trigger().textContent).toContain("Overwrite");
  });

  it("is changed by keyboard", async () => {
    const { user, engine } = await open("all");

    trigger().focus();
    await user.keyboard("{Enter}");
    await user.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    await flush();

    expect((await engine.settingsGet())["storage.conflict"]).toBe("skip");
  });

  it("follows a value another window set", async () => {
    const { engine } = await open("all");

    await engine.settingsPatch({ "storage.conflict": "fail" });
    await flush();

    expect(trigger().textContent).toContain("Fail");
  });

  it("is disabled, with the policy's note, when the managed policy fixes it", async () => {
    await open("policy-locked");

    expect((trigger() as HTMLButtonElement).disabled).toBe(true);
    expect(trigger().textContent).toContain("Fail");
    expect(screen.getAllByText("Set by your organization's policy.").length).toBeGreaterThan(0);
  });

  it("is disabled when a variable fixes it, and the variable is named", async () => {
    await open("conflict-setting-variable");

    expect((trigger() as HTMLButtonElement).disabled).toBe(true);
    expect(trigger().textContent).toContain("Skip");
    expect(screen.getByText(/BITWIRE_STORAGE_CONFLICT/)).toBeTruthy();
  });

  it("returns to Rename with Restore defaults", async () => {
    const { user, engine } = await open("conflict-setting-stored");
    expect(trigger().textContent).toContain("Overwrite");

    await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    await user.click(screen.getByRole("button", { name: "Restore" }));
    await flush();

    expect((await engine.settingsGet())["storage.conflict"]).toBe("rename");
    expect(trigger().textContent).toContain("Rename");
  });
});
