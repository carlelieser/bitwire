import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { type ScenarioName, SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { restore, type Stores } from "./actions";
import { search, SECTIONS } from "./catalog";
import { createDownloadLimit } from "./downloadLimit";
import { createEngineSettings } from "./engine";
import { fromFile } from "./hosts";
import { createPresetEditor, presetEntry, withoutPreset, withPreset } from "./presets";

const NOW = 1_800_000_000;

/** The settings store over a fake engine that has started `scenario`, with the calls it received. */
async function subject(scenario: ScenarioName = "all") {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  const patches: unknown[] = [];
  const call = transport.call.bind(transport);
  transport.call = (method: string, params?: unknown) => (method === "settings.patch" && patches.push(params), call(method, params));
  await transport.connect();
  const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
  await settings.patch({});
  patches.length = 0;
  return { settings, patches, limit: createRoot(() => createDownloadLimit(settings)), editor: createRoot(() => createPresetEditor(settings)) };
}

describe("presetEntry", () => {
  it("takes a limit in the forms the palette does, as the text the engine keeps", () => {
    expect(presetEntry("5")).toEqual({ value: "5MB" });
    expect(presetEntry(" 500k ")).toEqual({ value: "500KB" });
    expect(presetEntry("1.5M")).toEqual({ value: "1500KB" });
    expect(presetEntry("2g")).toEqual({ value: "2GB" });
  });

  it("says what a preset is when the text is not one or is out of range", () => {
    for (const text of ["", "off", "fast"]) {
      expect(presetEntry(text)).toEqual({ problem: "Enter a preset such as 5 or 500k." });
    }
    for (const text of ["0", "0.5k", "101g"]) {
      expect(presetEntry(text)).toEqual({ problem: "Each preset must be from 1 KB/s to 100 GB/s." });
    }
  });

  it("builds the list to send and leaves its order and repeats to the engine", () => {
    expect(withPreset(["1MB", "5MB"], "2MB")).toEqual(["1MB", "5MB", "2MB"]);
    expect(withPreset(["1MB"], "1MB")).toEqual(["1MB", "1MB"]);
    expect(withoutPreset(["1MB", "5MB", "10MB"], 1)).toEqual(["1MB", "10MB"]);
  });
});

describe("the presets list", () => {
  it("shows what the engine stored: slowest first and each once", async () => {
    const { editor, patches } = await subject();

    editor.setText("2");
    await editor.add();
    editor.setText("5000k");
    await editor.add();

    expect(patches).toEqual([{ "limits.presets": ["1MB", "5MB", "10MB", "2MB"] }, { "limits.presets": ["1MB", "2MB", "5MB", "10MB", "5MB"] }]);
    expect(editor.presets()).toEqual(["1MB", "2MB", "5MB", "10MB"]);
    expect(editor.text()).toBe("");
    expect(editor.problem()).toBeUndefined();
  });

  it("words the refusal of a ninth preset from its rule and keeps the eight", async () => {
    const { editor } = await subject("limits-stored");
    editor.setText("3");

    await editor.add();

    expect(editor.problem()).toMatchObject({ text: "Keep at most 8 presets." });
    expect(editor.presets()).toHaveLength(8);
    expect(editor.text()).toBe("3");
  });

  it("sends nothing and says so for text that is not a limit", async () => {
    const { editor, patches } = await subject();
    editor.setText("fast");

    await editor.add();

    expect(patches).toEqual([]);
    expect(editor.problem()).toBe("Enter a preset such as 5 or 500k.");
    editor.setText("fast!");
    expect(editor.problem()).toBeUndefined();
  });

  it("removes a preset", async () => {
    const { editor, patches } = await subject();

    await editor.remove(1);

    expect(patches).toEqual([{ "limits.presets": ["1MB", "10MB"] }]);
    expect(editor.presets()).toEqual(["1MB", "10MB"]);
  });

  it("cannot change presets a variable sets, and says which", async () => {
    const { editor, settings } = await subject("limits-variable");

    expect(settings.isEditable("limits.presets")).toBe(false);
    expect(settings.fixedBy("limits.presets")).toBe("Set by the BITWIRE_LIMITS_DOWNLOAD variable.");
    expect(editor.isEditable()).toBe(false);
  });
});

describe("the download limit", () => {
  const on = (amount: string, unit: "KB" | "MB" = "MB") => ({ isOn: true, amount, unit });

  it("starts off when the engine has no limit, and shows the one it has", async () => {
    expect((await subject()).limit.draft()).toEqual({ isOn: false, amount: "", unit: "MB" });
    expect((await subject("limits-stored")).limit.draft()).toEqual({ isOn: true, amount: "2.5", unit: "MB" });
    expect((await subject("limits-file")).limit.draft()).toEqual({ isOn: true, amount: "10", unit: "MB" });
  });

  it("sends the limit as the engine's text, and null to remove it", async () => {
    const { limit, patches, settings } = await subject();

    await limit.commit(on("5"));
    expect(settings.view()?.["limits.download"]).toBe("5MB");
    await limit.commit(on("1.5"));
    await limit.commit({ isOn: false, amount: "1.5", unit: "MB" });

    expect(patches).toEqual([{ "limits.download": "5MB" }, { "limits.download": "1500KB" }, { "limits.download": null }]);
    expect(settings.view()?.["limits.download"]).toBeUndefined();
    expect(limit.draft().isOn).toBe(false);
  });

  it("sends nothing when the field says what is already in effect", async () => {
    const { limit, patches } = await subject("limits-stored");

    await limit.commit(on("2.5"));
    await limit.commit(on("2500", "KB"));
    await limit.commit(on("2.50"));

    expect(patches).toEqual([]);
  });

  it("keeps a number out of range on screen with the reason, and sends nothing", async () => {
    const { limit, patches } = await subject();

    await limit.commit(on("100001"));

    expect(patches).toEqual([]);
    expect(limit.draft()).toEqual(on("100001"));
    expect(limit.problem()).toBe("Enter a speed from 1 KB/s to 100 GB/s.");
    await limit.commit(on("7"));
    expect(limit.problem()).toBeUndefined();
  });

  it("goes back to the limit in effect, with the engine's reason, when a variable fixes it", async () => {
    const { limit, settings } = await subject("limits-variable");

    await limit.commit({ isOn: false, amount: "5", unit: "MB" });

    expect(limit.problem()).toMatchObject({ text: "Set by the BITWIRE_LIMITS_DOWNLOAD variable." });
    expect(limit.draft()).toEqual({ isOn: true, amount: "5", unit: "MB" });
    expect(settings.isEditable("limits.download")).toBe(false);
  });

  it("drops what was typed when the section is restored", async () => {
    const { limit, settings } = await subject("limits-stored");
    await limit.commit(on("abc"));

    await settings.reset(["limits.download", "limits.presets"]);

    expect(limit.draft().isOn).toBe(false);
    expect(limit.problem()).toBeUndefined();
  });
});

describe("the Limits section", () => {
  it("lists the download limit and the presets in the spec's order, after Connections", () => {
    const ids = SECTIONS.map((section) => section.id);
    expect(ids.indexOf("limits")).toBe(ids.indexOf("connections") + 1);
    expect(SECTIONS.find((section) => section.id === "limits")?.settings).toEqual({ download: "Limit download speed", presets: "Presets" });
  });

  it("is found by its name and by its settings", () => {
    expect(search(SECTIONS, "limits").map((section) => section.id)).toEqual(["limits"]);
    expect(search(SECTIONS, "download speed").map((section) => [section.id, Object.keys(section.settings)])).toEqual([["limits", ["download"]]]);
    expect(search(SECTIONS, "preset").map((section) => [section.id, Object.keys(section.settings)])).toEqual([["limits", ["presets"]]]);
  });

  it("restores the limit and the presets together, and shows the defaults and their source", async () => {
    const { settings } = await subject("limits-stored");

    expect(await restore({ engine: settings, client: { reset: () => undefined } } as unknown as Stores, "limits")).toBeUndefined();

    expect(settings.view()?.["limits.download"]).toBeUndefined();
    expect(settings.view()?.["limits.presets"]).toEqual(["1MB", "5MB", "10MB"]);
    expect(settings.view()?.sources["limits.download"]).toEqual({ layer: "default" });
  });

  it("names the file a limit comes from, and the variable that fixes one", async () => {
    const file = await subject("limits-file");
    const variable = await subject("limits-variable");

    expect(fromFile(file.settings.view()?.sources["limits.download"])).toBe("Set in /Users/preview/.config/bitwire/config.toml.");
    expect(fromFile(file.settings.view()?.sources["limits.presets"])).toBe("Set in /Users/preview/.config/bitwire/config.toml.");
    expect(variable.settings.fixedBy("limits.download")).toBe("Set by the BITWIRE_LIMITS_DOWNLOAD variable.");
    expect(file.settings.fixedBy("limits.download")).toBeUndefined();
  });
});
