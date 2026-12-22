import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/name-cases.json";
import type { ConflictPolicy, NamePreview } from "../engine/rpc.gen";
import { FakeEngine } from "./engine";
import { type NamedJob, previewNames } from "./fakeNames";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const LINK = "https://files.example.org/a.zip";
const FINISHED = "complete-example.pdf";
const UNFINISHED = "finishing-in-a-few-seconds.zip";

async function preview(names: string[], conflict: ConflictPolicy): Promise<NamePreview[]> {
  const fake = new FakeEngine(SCENARIOS.all, NOW);
  const result = await fake.jobPreviewNames({ inputs: names.map((name) => ({ input: LINK, name })), options: { conflict } });
  return result.names;
}

const numbered = (name: string): NamePreview => ({ kind: "save_as", name, numbered: true });

describe("the fake engine's name preview", () => {
  it("numbers a taken name under rename, and says what each other policy does with it", async () => {
    expect(await preview([FINISHED], "rename")).toEqual([numbered("complete-example (1).pdf")]);
    expect(await preview([FINISHED], "overwrite")).toEqual([{ kind: "replace", name: FINISHED }]);
    expect(await preview([FINISHED], "skip")).toEqual([{ kind: "left_out" }]);
    expect(await preview([FINISHED], "fail")).toEqual([{ kind: "will_fail", policy: "fail" }]);
  });

  it("numbers around the name of an unfinished job and of an earlier row, under every policy", async () => {
    for (const policy of ["rename", "overwrite", "skip", "fail"] as const) {
      expect(await preview([UNFINISHED], policy)).toEqual([numbered("finishing-in-a-few-seconds (1).zip")]);
      expect(await preview(["twin.bin", "twin.bin"], policy)).toEqual([{ kind: "save_as", name: "twin.bin", numbered: false }, numbered("twin (1).bin")]);
    }
  });

  it("will not replace a folder", async () => {
    expect(await preview(["Documents"], "overwrite")).toEqual([{ kind: "folder_in_the_way" }]);
    expect(await preview(["Documents"], "rename")).toEqual([numbered("Documents (1)")]);
  });

  it("takes a row without its own name as the probe's, and stops a skip row that was not left out", async () => {
    const fake = new FakeEngine(SCENARIOS.all, NOW);

    const result = await fake.jobPreviewNames({ inputs: [{ input: LINK, suggestedName: FINISHED }, { input: LINK }, { input: LINK, name: "a/b" }], options: { conflict: "skip" } });

    expect(result.names).toEqual([{ kind: "will_fail", policy: "skip" }, { kind: "unnamed" }, { kind: "invalid_name" }]);
  });

  it("refuses overwrite for a row without its own name, where the overwrite is", async () => {
    const fake = new FakeEngine(SCENARIOS.all, NOW);

    await expect(fake.jobPreviewNames({ inputs: [{ input: LINK, conflict: "overwrite" }] })).rejects.toMatchObject({ data: { field: "conflict", path: "inputs[0].conflict" } });
    await expect(fake.jobPreviewNames({ inputs: [{ input: LINK }], options: { conflict: "overwrite" } })).rejects.toMatchObject({ data: { path: "options.conflict" } });
  });
});

interface SharedCase {
  about: string;
  name: string;
  policy: ConflictPolicy;
  files: string[];
  held: string[];
  expected: NamePreview;
}

describe("the fake engine's names beside the engine's", () => {
  it.each(sharedCases as SharedCase[])("names as the engine does: $about", (shared) => {
    const jobs: NamedJob[] = [...shared.files.map((name): NamedJob => ({ name, state: "complete" })), ...shared.held.map((name): NamedJob => ({ name, state: "active" }))];

    const result = previewNames(jobs, { inputs: [{ input: LINK, name: shared.name }] }, { policy: shared.policy });

    expect(result.names).toEqual([shared.expected]);
  });
});

describe("the fake engine's name preview with sorting on", () => {
  it("looks in the folder the row's category sorts it into, by its name or the probe's type", async () => {
    const fake = new FakeEngine(SCENARIOS["category-field"], NOW);
    const ask = async (inputs: { input: string; name: string }[]) => (await fake.jobPreviewNames({ inputs })).names;

    expect(await ask([{ input: LINK, name: "finished-report.pdf" }])).toEqual([numbered("finished-report (1).pdf")]);
    expect(await ask([{ input: LINK, name: "finished-report.mkv" }])).toEqual([{ kind: "save_as", name: "finished-report.mkv", numbered: false }]);
  });
});
