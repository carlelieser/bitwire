// How much of the add dialog's plugin work one edit costs (PLUGINS §7.5 "The
// add dialog"): over many rows, an edit to one section's field checks that
// section's values again and no other row's.

import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { ProbeResult } from "../engine/rpc.gen";
import type { Plugins } from "../plugins/context";
import type { ContributionsState, PluginEntry } from "../plugins/contributions";
import { checkDescription } from "../plugins/decode";
import { type FormState, problemsOf, shownProblems } from "../plugins/form";
import type { PluginGateway } from "../plugins/gateway";
import { ManualScheduler } from "../testing/manualScheduler";
import { checking, type Entry, probed } from "./model";
import { createRowStore } from "./rows";
import { createAddPlugins } from "./pluginForms";

vi.mock("../plugins/form", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../plugins/form")>();
  return { ...actual, shownProblems: vi.fn(actual.shownProblems), problemsOf: vi.fn(actual.problemsOf) };
});

const ROWS = 200;

const DOC = { version: 1, addDialog: [{ extension: "releases", fields: [{ id: "count", type: "number", label: "Copies", min: 1, max: 3 }] }] };

function described() {
  const checked = checkDescription(DOC);
  if (!checked.isValid) {
    throw new Error(`test description is not valid: ${checked.problem}`);
  }
  return checked.value;
}

const GH: PluginEntry = { plugin: { id: "dev.gh", name: "GitHub Releases", version: "1", description: "", status: "enabled", isSideloaded: false, hasUi: true, capabilities: [] }, description: described() };

function setup() {
  const rows: Entry[] = Array.from({ length: ROWS }, (_, index) => probed(checking(`https://github.com/a/b/releases/${index}.iso`), { kind: "ready", probe: { suggestedName: `${index}.iso` } as ProbeResult }));
  const gateway = { isAvailable: true, probeFields: () => ({ plugin: { id: "dev.gh", extension: "releases" } }) } as unknown as PluginGateway;
  const plugins = { gateway, scheduler: new ManualScheduler(), view: () => ({ kind: "loaded" }) as ContributionsState, entries: () => [GH] } as unknown as Plugins;
  const added = createRoot(() => {
    const store = createRowStore();
    store.replace(rows.map((entry) => entry.input), (input) => rows.find((entry) => entry.input === input) as Entry);
    return createAddPlugins({ plugins, rows: store, queue: () => undefined, shown: () => rows[0], reprobe: () => undefined });
  });
  return { rows, added };
}

/** The forms whose problems were worked out since the counts were last cleared. */
const checkedForms = () => [...vi.mocked(shownProblems).mock.calls, ...vi.mocked(problemsOf).mock.calls].map(([form]) => form as FormState);

afterEach(() => vi.clearAllMocks());

describe("one edit in the add dialog's plugin sections", () => {
  it("checks the edited section again, and no other row's", async () => {
    const { rows, added } = setup();
    rows.forEach((entry) => added.blocker(entry));
    expect(checkedForms().length).toBeGreaterThanOrEqual(ROWS);

    vi.clearAllMocks();
    rows.forEach((entry) => added.blocker(entry));
    expect(checkedForms()).toEqual([]);

    const target = added.rowSections(rows[0] as Entry)[0]?.target ?? "";
    added.edit(target, "count", 7);
    rows.forEach((entry) => added.blocker(entry));
    expect(checkedForms().length).toBeGreaterThan(0);
    expect(checkedForms().every((form) => form.values.get("count") === 7)).toBe(true);
    expect(added.blocker(rows[0] as Entry)?.text).toBe("Options not valid");
  });
});
