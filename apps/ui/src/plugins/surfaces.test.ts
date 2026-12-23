import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import type { PluginEntry } from "./contributions";
import { checkDescription } from "./decode";
import { globalCall, pluginMenu, withPluginGroup } from "./menu";
import { formatMeta } from "./metaFormat";
import type { Description } from "./schema";
import { columnsOf, columnValue, contextItems, contributors, panelsFor, paletteItems, pluginPause } from "./surfaces";
import type { PluginView } from "./wire";

function described(raw: unknown): Description {
  const checked = checkDescription(raw);
  if (!checked.isValid) {
    throw new Error(`test description is not valid: ${checked.problem}`);
  }
  return checked.value;
}

const view = (id: string, status: PluginView["status"] = "enabled"): PluginView => ({ id, name: id.toUpperCase(), version: "1", description: "", status, isSideloaded: false, hasUi: true, capabilities: [] });

const DOC = described({
  version: 1,
  settings: [{ id: "token", type: "secret", label: "Token" }, { id: "topic", type: "string", label: "Topic" }],
  contextActions: [
    { id: "iso", label: "For disk images", when: "job.ext == 'iso'" },
    { id: "signed", label: "Signed in", when: "settings.token == 'saved'" },
    { id: "topic", label: "With a topic", when: "settings.topic != ''" },
    { id: "one", label: "One at a time", when: "selection.count == 1" },
  ],
  globalActions: [{ id: "check", label: "Check now" }, { id: "tray", label: "Tray only", placement: "tray" }],
  columns: [{ id: "release", label: "Release", metaKey: "release" }],
  jobPanels: [{ id: "panel", label: "Release", when: "job.meta.release != ''", fields: [{ label: "Tag", metaKey: "release" }, { label: "Size", metaKey: "bytes", format: "bytes" }, { label: "Missing", metaKey: "none" }] }],
});

const entries = (settings: Record<string, unknown> = { token: true, topic: "" }): PluginEntry[] => [
  { plugin: view("a"), description: DOC, settings },
  { plugin: view("off", "disabled"), description: DOC },
  { plugin: view("bad"), problem: "`document.version` is not valid" },
];

const iso = job("j1", { name: "disk.iso" });
const zip = job("j2", { name: "files.zip" });
const noFields = () => ({});

describe("plugin surfaces", () => {
  it("take only enabled plugins whose description checked, reading a saved secret as saved", () => {
    const found = contributors(entries());
    expect(found.map((plugin) => plugin.id)).toEqual(["a"]);
    expect(found[0]?.settings).toEqual({ token: "saved", topic: "" });
    expect(contributors(entries({ token: "the secret itself" }))[0]?.settings).toEqual({ token: "" });
  });

  it("read only the settings the engine sent as their own keys, never one an object inherits", () => {
    const inherited = Object.assign(Object.create({ topic: "inherited", token: true }) as Record<string, unknown>, {});
    expect(contributors(entries(inherited))[0]?.settings).toEqual({ token: "" });
  });

  it("keep the contributions of a plugin whose update awaits approval, which still runs its current version", () => {
    const waiting: PluginEntry[] = [{ plugin: view("w", "updateNeedsApproval"), description: DOC, settings: {} }];
    expect(contributors(waiting).map((plugin) => plugin.id)).toEqual(["w"]);
    expect(paletteItems(contributors(waiting)).map((item) => item.action.id)).toEqual(["check"]);
  });

  it("list a context action when its predicate holds for every selected job, acting on all of them", () => {
    const labels = (jobs: JobView[]) => contextItems(contributors(entries()), jobs, noFields).map((item) => item.action.label);
    expect(labels([iso])).toEqual(["For disk images", "Signed in", "One at a time"]);
    expect(labels([iso, zip])).toEqual(["Signed in"]);
    expect(contextItems(contributors(entries()), [iso, zip], noFields)[0]?.jobIds).toEqual(["j1", "j2"]);
    expect(labels([])).toEqual([]);
  });

  it("put the plugin group before Cancel and Remove, and give every item a call", () => {
    const menu = pluginMenu(contextItems(contributors(entries()), [iso], noFields));
    const groups = withPluginGroup([[{ id: "pause", label: "Pause" }], [{ id: "cancel", label: "Cancel…" }]], menu.group);
    expect(groups.map((group) => group[0]?.id)).toEqual(["pause", "plugin:a/iso", "cancel"]);
    expect(withPluginGroup([[{ id: "open", label: "Open" }]], menu.group).map((group) => group[0]?.id)).toEqual(["open", "plugin:a/iso"]);
    expect(withPluginGroup([[{ id: "open", label: "Open" }]], [])).toHaveLength(1);
    expect(menu.calls.get("plugin:a/iso")).toEqual({ pluginId: "a", pluginName: "A", actionId: "iso", label: "For disk images", jobIds: ["j1"] });
  });

  it("list palette actions only, as calls about no job", () => {
    const items = paletteItems(contributors(entries()));
    expect(items.map((item) => item.action.id)).toEqual(["check"]);
    expect(items[0] === undefined ? undefined : globalCall(items[0]).jobIds).toEqual([]);
  });

  it("show a panel whose when holds, with the rows the job has values for", () => {
    const fields = { pluginMeta: { a: { release: "v2", bytes: "2000000" } } };
    const panels = panelsFor(contributors(entries()), iso, fields);
    expect(panels.map((panel) => panel.rows.map((row) => [row.label, formatMeta(row.value, row.format, 1000)]))).toEqual([
      [
        ["Tag", "v2"],
        ["Size", "2.0 MB"],
      ],
    ]);
    expect(panelsFor(contributors(entries()), iso, {})).toEqual([]);
  });

  it("name each column by plugin and read its value from the job's metadata", () => {
    const [column] = columnsOf(contributors(entries()));
    expect(column?.key).toBe("plugin:a:release");
    expect(column === undefined ? undefined : [columnValue(column, { pluginMeta: { a: { release: "v2" } } }), columnValue(column, {})]).toEqual(["v2", undefined]);
  });

  it("read a job's metadata by the plugin's own keys, cleaned, and the plugin a job names cleaned", () => {
    const hostile = described({ version: 1, columns: [{ id: "c", label: "C", metaKey: "constructor" }, { id: "t", label: "T", metaKey: "toString" }], jobPanels: [{ id: "p", label: "P", fields: [{ label: "Proto", metaKey: "hasOwnProperty" }, { label: "Shown", metaKey: "shown" }] }] });
    const found = contributors([{ plugin: view("a"), description: hostile, settings: {} }]);
    const fields = { pluginMeta: { a: { shown: `\u202E${"x".repeat(500)}`, toString: "own" } } };
    expect(columnsOf(found).map((column) => columnValue(column, fields))).toEqual([undefined, "own"]);
    const [panel] = panelsFor(found, iso, fields);
    expect(panel?.rows.map((row) => row.label)).toEqual(["Shown"]);
    expect([...(panel?.rows[0]?.value ?? "")]).toHaveLength(200);
    expect(panel?.rows[0]?.value).not.toContain("\u202E");
    expect(panelsFor(found, iso, { pluginMeta: { constructor: { shown: "v" } } as never })).toEqual([]);
    const pause = pluginPause(job("j", { state: "paused", pausedReason: "adapter_disabled" }), { plugin: { id: "m", name: `\u202Eevil${"n".repeat(100_000)}` } });
    expect(pause?.pluginName).not.toContain("\u202E");
    expect([...(pause?.pluginName ?? "")]).toHaveLength(80);
  });

  it("keep a url row's whole address to open while it shows the value cut", () => {
    const linked = described({ version: 1, jobPanels: [{ id: "p", label: "P", fields: [{ label: "Notes", metaKey: "notes", format: "url" }, { label: "Bad", metaKey: "bad", format: "url" }] }] });
    const address = `https://example.com/${"a".repeat(300)}`;
    const [panel] = panelsFor(contributors([{ plugin: view("a"), description: linked, settings: {} }]), iso, { pluginMeta: { a: { notes: address, bad: "javascript:alert(1)" } } });
    expect(panel?.rows.map((row) => row.link)).toEqual([address, undefined]);
    expect([...(panel?.rows[0]?.value ?? "")]).toHaveLength(200);
  });

  it("tell a question and a turned-off plugin apart, and nothing without the plugin", () => {
    const plugin = { id: "m", name: "Mirror Finder" };
    expect(pluginPause(job("j", { state: "paused", pausedReason: "input_required" }), { plugin, inputForm: { title: "Q" } })).toEqual({ kind: "answer", pluginId: "m", pluginName: "Mirror Finder", form: { title: "Q" } });
    expect(pluginPause(job("j", { state: "paused", pausedReason: "adapter_disabled" }), { plugin })?.kind).toBe("turnOn");
    expect(pluginPause(job("j", { state: "paused", pausedReason: "adapter_disabled" }), {})).toBeUndefined();
    expect(pluginPause(job("j", { state: "paused", pausedReason: "input_required" }), { plugin })).toBeUndefined();
  });
});

describe("formatMeta", () => {
  it("shows each format, and text for a value that isn't one", () => {
    expect(formatMeta("90", "duration", 1000)).toBe("2 min");
    expect(formatMeta("1234567", "number", 1000)).toBe((1234567).toLocaleString());
    expect(formatMeta("soon", "datetime", 1000)).toBe("soon");
    expect(formatMeta("<b>x</b>\u200B", "text", 1000)).toBe("<b>x</b>");
  });
});
