import { describe, expect, it } from "vitest";

import { entryPluginFields, MAX_PROBE_STEPS, probePluginFields, rowFacts, rowSections } from "./addFields";
import type { PluginEntry } from "./contributions";
import { checkDescription } from "./decode";
import { shownFields, startForm } from "./form";
import type { Description } from "./schema";
import type { PluginView } from "./wire";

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
    { extension: "empty", fields: [] },
  ],
  stepOptions: [
    { extension: "fetch", fields: [{ id: "lang", type: "string", label: "Language", default: "en" }] },
    { extension: "pack", fields: [{ id: "level", type: "number", label: "Level" }] },
  ],
});

const entries: PluginEntry[] = [
  { plugin: view("a"), description: DOC },
  { plugin: view("waiting", "updateNeedsApproval"), description: DOC },
  { plugin: view("off", "disabled"), description: DOC },
  { plugin: view("refused"), problem: "`document.version` is not valid" },
  { plugin: view("loading"), isLoading: true },
];

describe("the sections a row shows", () => {
  it("shows the resolver's add-dialog fields, then each step's options, in the probe's order", () => {
    const shown = rowSections(entries, { plugin: { id: "a", extension: "releases" }, steps: [{ pluginId: "a", extension: "pack", scope: "batch" }, { pluginId: "a", extension: "fetch", scope: "resource" }] });
    expect(shown.sections.map((section) => [section.key, section.pluginName, section.isShared])).toEqual([
      ["answers:a", "a plugin", false],
      ["plugin:a/pack", "a plugin", true],
      ["plugin:a/fetch", "a plugin", false],
    ]);
    expect(shown.off).toEqual([]);
  });

  it("shows a plugin awaiting approval of an update, which still runs", () => {
    expect(rowSections(entries, { plugin: { id: "waiting", extension: "releases" } }).sections.map((section) => section.key)).toEqual(["answers:waiting"]);
  });

  it("names a plugin that is turned off, or whose description was refused, and shows none of its fields", () => {
    const shown = rowSections(entries, { plugin: { id: "off", extension: "releases" }, steps: [{ pluginId: "refused", extension: "fetch", scope: "job" }, { pluginId: "off", extension: "fetch", scope: "job" }] });
    expect(shown).toEqual({ sections: [], off: ["off plugin", "refused plugin"] });
  });

  it("shows nothing of a plugin the list does not have or has not described yet, nor of an extension without fields", () => {
    const shown = rowSections(entries, { plugin: { id: "loading", extension: "releases" }, steps: [{ pluginId: "gone", extension: "fetch", scope: "job" }, { pluginId: "a", extension: "empty", scope: "job" }, { pluginId: "a", extension: "nope", scope: "job" }] });
    expect(shown).toEqual({ sections: [], off: [] });
  });

  it("shows a step named twice once", () => {
    const steps = [{ pluginId: "a", extension: "fetch", scope: "job" as const }, { pluginId: "a", extension: "fetch", scope: "job" as const }];
    expect(rowSections(entries, { steps }).sections).toHaveLength(1);
  });
});

describe("a probe answer's plugin fields", () => {
  it("reads the resolver and the steps", () => {
    const raw = { size: 1, plugin: { id: "a.b", extension: "main" }, steps: [{ pluginId: "a.b", extension: "fetch", scope: "job" }] };
    expect(probePluginFields(raw)).toEqual({ plugin: { id: "a.b", extension: "main" }, steps: [{ pluginId: "a.b", extension: "fetch", scope: "job" }] });
  });

  it("leaves out what is malformed or hostile", () => {
    const raw = {
      plugin: { id: "a\"]", extension: "main" },
      steps: [null, "x", { pluginId: "a", extension: "e", scope: "forever" }, { pluginId: "<b>", extension: "e", scope: "job" }, { pluginId: "ok", extension: "e", scope: "batch" }],
    };
    expect(probePluginFields(raw)).toEqual({ steps: [{ pluginId: "ok", extension: "e", scope: "batch" }] });
    expect(probePluginFields(null)).toEqual({});
    expect(probePluginFields({ steps: { length: 3 } })).toEqual({});
  });

  it("reads at most sixteen steps", () => {
    const steps = Array.from({ length: 40 }, (_, index) => ({ pluginId: "a", extension: `e${index}`, scope: "job" }));
    expect(probePluginFields({ steps }).steps).toHaveLength(MAX_PROBE_STEPS);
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

  it("lets visibleWhen read the row, and nothing a job would have", () => {
    const doc = described({
      version: 1,
      addDialog: [
        {
          extension: "main",
          fields: [
            { id: "video", type: "bool", label: "Video", visibleWhen: "job.ext == 'mkv' && job.host =~ '*.example.com'" },
            { id: "queued", type: "bool", label: "Queued", visibleWhen: "job.state == 'queued'" },
            { id: "unknown", type: "bool", label: "Not yet known", visibleWhen: "job.state != 'queued'" },
          ],
        },
      ],
    });
    const fields = doc.addDialog[0]?.fields ?? [];
    const job = rowFacts({ input: "https://cdn.example.com/a", name: "a.mkv" });
    expect(shownFields({ ...startForm(fields), job }).map((field) => field.id)).toEqual(["video"]);
    expect(shownFields({ ...startForm(fields), job: rowFacts({ input: "https://cdn.example.com/a", name: "a.iso" }) })).toEqual([]);
  });
});

describe("what a row's entry carries", () => {
  const [answers, , step] = rowSections(entries, { plugin: { id: "a", extension: "releases" }, steps: [{ pluginId: "a", extension: "pack", scope: "batch" }, { pluginId: "a", extension: "fetch", scope: "job" }] }).sections;

  it("puts the resolver's values under its id and a step's under its name", () => {
    if (answers === undefined || step === undefined) {
      throw new Error("the test document has no sections");
    }
    expect(entryPluginFields([{ section: answers, values: { quality: "1080p" } }, { section: step, values: { lang: "de" } }])).toEqual({ answers: { a: { quality: "1080p" } }, stepOptions: { "plugin:a/fetch": { lang: "de" } } });
  });

  it("sends nothing for sections that hold nothing", () => {
    if (answers === undefined || step === undefined) {
      throw new Error("the test document has no sections");
    }
    expect(entryPluginFields([{ section: answers, values: {} }, { section: step, values: {} }])).toEqual({});
  });
});
