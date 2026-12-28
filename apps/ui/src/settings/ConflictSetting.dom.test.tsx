import { render, screen, within } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import type { EngineConnection } from "../engine/session";
import type { SettingsView } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { withConflict } from "../preview/settings";
import { type Scenario, type ScenarioName, SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { afterTypedAhead, person } from "../testing/user";
import { sections } from "./catalog";
import { createClientSettings } from "./client";
import { createEngineSettings } from "./engine";
import { SectionContent } from "./SectionContent";

const NOW = 1_800_000_000;
const LABEL = "When a file already exists";
const flush = () => vi.advanceTimersByTimeAsync(0);

async function open(scenario: ScenarioName | Scenario) {
  const engine = new FakeEngine(typeof scenario === "string" ? SCENARIOS[scenario] : scenario, NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const settings = createRoot(() => createEngineSettings(api, transport, () => true));
  const client = createRoot(() => createClientSettings({ storage: localStorage, announce: () => undefined }));
  const section = sections().find((candidate) => candidate.id === "downloads");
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

const NOTE = "Overwrite moves an existing file with the same name to the Trash when a download completes.";
const asked = () => screen.queryByRole("alertdialog");

describe("the file-conflict setting", () => {
  it("shows the engine's value and offers every policy the engine accepts, picked by pointer", async () => {
    const { user, engine } = await open("all");
    expect(trigger().textContent).toContain("Rename");

    await user.click(trigger());
    const names = within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.textContent);
    await user.click(screen.getByRole("option", { name: "Fail" }));
    await flush();

    expect(names).toEqual(["Rename", "Overwrite", "Skip", "Fail"]);
    expect((await engine.settingsGet())["storage.conflict"]).toBe("fail");
    expect(trigger().textContent).toContain("Fail");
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

  it("says what Overwrite does under the row while it is the value, and not otherwise", async () => {
    const { user } = await open("conflict-setting-stored");
    expect(screen.getByText(NOTE)).toBeTruthy();

    await user.click(trigger());
    await user.click(screen.getByRole("option", { name: "Skip" }));
    await flush();

    expect(screen.queryByText(NOTE)).toBeNull();
  });

  it("asks before the person changes it to Overwrite, and Keep current setting leaves the old value", async () => {
    const { user, engine } = await open("all");

    await user.click(trigger());
    await user.click(screen.getByRole("option", { name: "Overwrite" }));
    await flush();
    expect(within(asked() as HTMLElement).getByText("Overwrite existing files?")).toBeTruthy();
    expect((await engine.settingsGet())["storage.conflict"]).toBe("rename");

    await user.click(screen.getByRole("button", { name: "Keep current setting" }));
    await flush();

    expect(asked()).toBeNull();
    expect((await engine.settingsGet())["storage.conflict"]).toBe("rename");
    expect(trigger().textContent).toContain("Rename");
    expect(screen.queryByText(NOTE)).toBeNull();
  });

  it("changes to Overwrite once confirmed, by pointer", async () => {
    const { user, engine } = await open("all");
    await user.click(trigger());
    await user.click(screen.getByRole("option", { name: "Overwrite" }));
    await flush();

    await user.click(screen.getByRole("button", { name: "Use Overwrite" }));
    await flush();

    expect((await engine.settingsGet())["storage.conflict"]).toBe("overwrite");
    expect(asked()).toBeNull();
  });

  it("changes to Overwrite once confirmed, by keyboard", async () => {
    const { user, engine } = await open("all");

    trigger().focus();
    await user.keyboard("{Enter}");
    await user.keyboard("{ArrowDown}");
    await user.keyboard("{Enter}");
    await flush();
    expect(asked()).not.toBeNull();
    expect(document.activeElement?.textContent).toBe("Keep current setting");
    await afterTypedAhead();
    await user.tab();
    await user.keyboard("{Enter}");
    await flush();

    expect((await engine.settingsGet())["storage.conflict"]).toBe("overwrite");
    expect(screen.getByRole("button", { name: new RegExp(`^${LABEL}`), hidden: true }).textContent).toContain("Overwrite");
    expect(screen.getByText(NOTE)).toBeTruthy();
  });

  it("keeps the old value when the dialog is dismissed with Escape", async () => {
    const { user, engine } = await open("all");
    await user.click(trigger());
    await user.click(screen.getByRole("option", { name: "Overwrite" }));
    await flush();

    await user.keyboard("{Escape}");
    await flush();

    expect(asked()).toBeNull();
    expect((await engine.settingsGet())["storage.conflict"]).toBe("rename");
  });

  it("asks nothing when Restore defaults brings back Rename", async () => {
    const { user } = await open("conflict-setting-stored");

    await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    await user.click(screen.getByRole("button", { name: "Restore" }));
    await flush();

    expect(asked()).toBeNull();
    expect(trigger().textContent).toContain("Rename");
  });
});

describe("the file-conflict setting, fixed", () => {
  it("shows the note and the variable together, with no dialog", async () => {
    await open("conflict-setting-overwrite-variable");

    expect((trigger() as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(`${NOTE} Set by the BITWIRE_STORAGE_CONFLICT variable.`)).toBeTruthy();
    expect(asked()).toBeNull();
  });
});

describe("the file-conflict setting, holding a policy this window does not know", () => {
  const stored = { ...SCENARIOS.all, settings: withConflict("merge" as SettingsView["storage.conflict"], { layer: "stored" }) };

  it("lists the stored value in its place among the choices, picked as it stands", async () => {
    const { user } = await open(stored);
    expect(trigger().textContent).toContain("merge");

    await user.click(trigger());
    const options = within(screen.getByRole("listbox")).getAllByRole("option");

    expect(options.map((option) => option.textContent)).toEqual(["merge", "Rename", "Overwrite", "Skip", "Fail"]);
    expect(options[0]?.getAttribute("aria-selected")).toBe("true");
  });
});
