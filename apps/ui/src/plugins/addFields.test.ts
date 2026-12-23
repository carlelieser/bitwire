import { describe, expect, it } from "vitest";

import { entryPluginFields, pluginsById, probePluginFields, rowFacts, rowSections } from "./addFields";
import { MAX_PLAN_STEPS, plannedRows } from "./addPlan";
import { addValues } from "./addValues";
import type { PluginEntry } from "./contributions";
import { checkDescription } from "./decode";
import { edit, shownFields, startForm } from "./form";
import type { Description } from "./schema";
import type { PlannedStep, PluginView } from "./wire";

function described(raw: unknown): Description {
  const checked = checkDescription(raw);
  if (!checked.isValid) {
    throw new Error(`test description is not valid: ${checked.problem}`);
  }
  return checked.value;
}

const view = (id: string, status: PluginView["status"] = "enabled"): PluginView => ({ id, name: `${id} plugin`, version: "1", description: "", status, isSideloaded: false, hasUi: true, capabilities: [] });

const DOC = described({
  version: 1,
  addDialog: [
    { extension: "releases", fields: [{ id: "quality", type: "select", label: "Quality", options: ["1080p", "720p"], default: "720p" }] },
    { extension: "tags", fields: [{ id: "tag", type: "string", label: "Tag" }] },
    { extension: "empty", fields: [] },
  ],
  stepOptions: [
    { extension: "fetch", fields: [{ id: "lang", type: "string", label: "Language", default: "en" }] },
    { extension: "pack", fields: [{ id: "level", type: "number", label: "Level" }] },
  ],
});

const byId = pluginsById([
  { plugin: view("dev.a"), description: DOC },
  { plugin: view("dev.waiting", "updateNeedsApproval"), description: DOC },
  { plugin: view("dev.off", "disabled"), description: DOC },
  { plugin: view("dev.refused"), problem: "`document.version` is not valid" },
  { plugin: view("dev.loading"), isLoading: true },
] satisfies PluginEntry[]);

const step = (pluginId: string, extension: string, scope: PlannedStep["scope"] = "job"): PlannedStep => ({ pluginId, extension, scope });

describe("the sections a row shows", () => {
  it("shows the resolver's add-dialog fields, then each planned step's options, in the plan's order", () => {
    const shown = rowSections(byId, { plugin: { id: "dev.a", extension: "releases" } }, [step("dev.a", "pack", "batch"), step("dev.a", "fetch", "resource")]);
    expect(shown.sections.map((section) => [section.key, section.extension, section.isShared])).toEqual([
      ["answers plugin:dev.a/releases", "plugin:dev.a/releases", false],
      ["steps plugin:dev.a/pack", "plugin:dev.a/pack", true],
      ["steps plugin:dev.a/fetch", "plugin:dev.a/fetch", false],
    ]);
  });

  it("keys a section by its extension, so another resolver of the plugin is another section", () => {
    const first = rowSections(byId, { plugin: { id: "dev.a", extension: "releases" } }, []).sections[0];
    const second = rowSections(byId, { plugin: { id: "dev.a", extension: "tags" } }, []).sections[0];
    expect(first?.key).not.toEqual(second?.key);
  });

  it("shows a plugin awaiting approval of an update, which still runs", () => {
    expect(rowSections(byId, { plugin: { id: "dev.waiting", extension: "releases" } }, []).sections).toHaveLength(1);
  });

  it("tells a plugin turned off from one whose description was refused or is still coming, and shows none of their fields", () => {
    const shown = rowSections(byId, { plugin: { id: "dev.off", extension: "releases" } }, [step("dev.refused", "fetch"), step("dev.off", "fetch"), step("dev.loading", "fetch")]);
    expect(shown).toEqual({ sections: [], off: ["dev.off plugin"], undescribed: ["dev.refused plugin"], loading: ["dev.loading plugin"] });
  });

  it("shows nothing of a plugin the list does not have, nor of an extension without fields", () => {
    const shown = rowSections(byId, {}, [step("dev.gone", "fetch"), step("dev.a", "empty"), step("dev.a", "nope")]);
    expect(shown).toEqual({ sections: [], off: [], undescribed: [], loading: [] });
  });

  it("shows a step named twice once", () => {
    expect(rowSections(byId, {}, [step("dev.a", "fetch"), step("dev.a", "fetch")]).sections).toHaveLength(1);
  });
});

describe("a probe answer's resolver", () => {
  it("reads the resolver and nothing of steps", () => {
    const raw = { size: 1, plugin: { id: "dev.a", extension: "main" }, steps: [{ pluginId: "dev.a", extension: "fetch", scope: "job" }] };
    expect(probePluginFields(raw)).toEqual({ plugin: { id: "dev.a", extension: "main" } });
  });

  it("leaves out an id or a name the grammar does not allow", () => {
    expect(probePluginFields({ plugin: { id: 'a"]', extension: "main" } })).toEqual({});
    expect(probePluginFields({ plugin: { id: "__proto__", extension: "main" } })).toEqual({});
    expect(probePluginFields({ plugin: { id: "dev.a", extension: "Main" } })).toEqual({});
    expect(probePluginFields(null)).toEqual({});
  });
});

describe("a plan's answer", () => {
  it("reads each row's steps, at most sixteen, and leaves out what is malformed", () => {
    const many = Array.from({ length: 40 }, (_, index) => step("dev.a", `e${index}`));
    const rows = plannedRows({ rows: [{ steps: [null, step("dev.a", "fetch"), { pluginId: "dev.a", extension: "x", scope: "forever" }, { pluginId: "<b>", extension: "x", scope: "job" }] }, { steps: many }] }, 3);
    expect(rows[0]).toEqual([step("dev.a", "fetch")]);
    expect(rows[1]).toHaveLength(MAX_PLAN_STEPS);
    expect(rows[2]).toEqual([]);
    expect(plannedRows("nonsense", 1)).toEqual([[]]);
  });
});

describe("a row's facts", () => {
  it("reads the link, the name it will be saved under, the probe, and the queue", () => {
    expect(rowFacts({ input: "https://cdn.example.com/a/Movie.MKV", name: "Movie.MKV", mime: "video/x-matroska", size: 42, queue: "q-work" })).toEqual({
      host: "cdn.example.com",
      scheme: "https",
      ext: "mkv",
      mime: "video/x-matroska",
      size: 42,
      queue: "q-work",
      tags: [],
      meta: {},
    });
  });

  it("reads the typed name, else the probe's, else the link's last path segment", () => {
    expect(rowFacts({ input: "https://x.example/a.zip", suggestedName: "b.iso" }).ext).toBe("iso");
    expect(rowFacts({ input: "https://x.example/a.zip", name: "c.tar", suggestedName: "b.iso" }).ext).toBe("tar");
    expect(rowFacts({ input: "https://x.example/dir/a.ZIP" }).ext).toBe("zip");
  });

  it("lets visibleWhen read the row, and nothing a job would have", () => {
    const doc = described({
      version: 1,
      addDialog: [
        {
          extension: "main",
          fields: [
            { id: "video", type: "bool", label: "Video", visibleWhen: "job.ext == 'mkv' && job.host =~ '*.example.com'" },
            { id: "queued", type: "bool", label: "Queued", visibleWhen: "job.state == 'queued'" },
          ],
        },
      ],
    });
    const fields = doc.addDialog[0]?.fields ?? [];
    expect(shownFields({ ...startForm(fields), job: rowFacts({ input: "https://cdn.example.com/a", name: "a.mkv" }) }).map((field) => field.id)).toEqual(["video"]);
    expect(shownFields({ ...startForm(fields), job: rowFacts({ input: "https://cdn.example.com/a", name: "a.iso" }) })).toEqual([]);
  });
});

describe("what a row's entry carries", () => {
  const [answers, , own] = rowSections(byId, { plugin: { id: "dev.a", extension: "releases" } }, [step("dev.a", "pack", "batch"), step("dev.a", "fetch")]).sections;
  const probed = { mime: "text/html", suggestedName: "v2.iso", size: 9 };

  it("keys each section's values by its extension in full, and carries what the probe found", () => {
    if (answers === undefined || own === undefined) {
      throw new Error("the test document has no sections");
    }
    expect(entryPluginFields([{ section: answers, values: { quality: "1080p" } }, { section: own, values: { lang: "de" } }], probed)).toEqual({
      answers: { "plugin:dev.a/releases": { quality: "1080p" } },
      stepOptions: { "plugin:dev.a/fetch": { lang: "de" } },
      ...probed,
    });
  });

  it("carries the facts the row was planned with when no section holds a value", () => {
    if (answers === undefined || own === undefined) {
      throw new Error("the test document has no sections");
    }
    expect(entryPluginFields([{ section: answers, values: {} }, { section: own, values: {} }], probed)).toEqual(probed);
    expect(entryPluginFields([], {})).toEqual({});
  });

  it("leaves a cleared field out instead of sending it empty", () => {
    const fields = DOC.stepOptions[0]?.fields ?? [];
    expect(addValues(edit(startForm(fields), "lang", ""))).toEqual({});
    expect(addValues(startForm(fields))).toEqual({ lang: "en" });
  });
});
