import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi, type FsFreeSpaceParams } from "../engine/rpc.gen";
import { checking, type Entry, probed } from "./model";
import { createFreeSpace, shortage, shortageText, sizeShare, type SpaceState } from "./space";
import { sumOf } from "./tally";

const MISSING = "free_space failed for /nowhere: no such folder";

const GB = 1_000_000_000;
const settle = () => new Promise((done) => setTimeout(done));

function sized(input: string, size: number | undefined): Entry {
  return probed(checking(input), { kind: "ready", probe: { hasRanges: true, ...(size === undefined ? {} : { size }) } });
}

/** The checked total of `entries`, as the dialog keeps it. */
const totalOf = (entries: readonly Entry[]) => sumOf(entries.map(sizeShare));

const known = (freeBytes: number): SpaceState => ({ kind: "known", space: { volume: "Backup", freeBytes } });

describe("shortage", () => {
  it("warns when the volume has less free than the checked rows add up to", () => {
    const entries = [sized("https://a.example/1", 3 * GB), sized("https://a.example/2", 2 * GB)];

    expect(shortage(totalOf(entries), known(5 * GB - 1))).toEqual({ volume: "Backup", total: 5 * GB, free: 5 * GB - 1, hasUnknownSizes: false });
    expect(shortage(totalOf(entries), known(5 * GB))).toBeUndefined();
    expect(shortage(totalOf(entries), known(9 * GB))).toBeUndefined();
  });

  it("counts only the rows that would be added", () => {
    const unchecked = { ...sized("https://a.example/2", 4 * GB), isChecked: false };
    const skipped = { ...sized("https://a.example/3", 4 * GB), duplicate: { of: {} as never, choice: "skip" as const } };
    const entries = [sized("https://a.example/1", 3 * GB), unchecked, skipped];

    expect(shortage(totalOf(entries), known(3 * GB))).toBeUndefined();
    expect(shortage(totalOf(entries), known(3 * GB - 1))?.total).toBe(3 * GB);
  });

  it("says when some sizes are unknown, adding up the ones that are known", () => {
    const entries = [sized("https://a.example/1", 3 * GB), sized("https://a.example/2", undefined), checking("https://a.example/3")];

    expect(shortage(totalOf(entries), known(GB))).toEqual({ volume: "Backup", total: 3 * GB, free: GB, hasUnknownSizes: true });
  });

  it("stays quiet when every size is unknown, since nothing is known to be too big", () => {
    expect(shortage(totalOf([sized("https://a.example/1", undefined)]), known(0))).toBeUndefined();
  });

  it("stays quiet while the free space is unknown", () => {
    const entries = [sized("https://a.example/1", 3 * GB)];

    expect(shortage(totalOf(entries), { kind: "checking" })).toBeUndefined();
    expect(shortage(totalOf(entries), { kind: "unavailable", reason: "No such folder" })).toBeUndefined();
  });
});

describe("shortageText", () => {
  it("names the volume and the sizes in the user's units", () => {
    const found = { volume: "Backup", total: 5 * GB, free: 2 * GB, hasUnknownSizes: false };

    expect(shortageText(found, 1000)).toBe("Not enough space on Backup. Needs 5.0 GB, 2.0 GB free.");
  });

  it("appends that some sizes are unknown", () => {
    const found = { volume: "Backup", total: 5 * GB, free: 2 * GB, hasUnknownSizes: true };

    expect(shortageText(found, 1000)).toBe("Not enough space on Backup. Needs 5.0 GB, 2.0 GB free. Some sizes are unknown.");
  });
});

describe("createFreeSpace", () => {
  function asking(answer: (params: FsFreeSpaceParams) => Promise<unknown>) {
    const asked: FsFreeSpaceParams[] = [];
    const api = new EngineApi({
      call: (_method: string, params?: unknown) => {
        asked.push(params as FsFreeSpaceParams);
        return answer(params as FsFreeSpaceParams);
      },
    });
    return { api, asked };
  }

  it("asks about the folder when the dialog opens and keeps the answer", async () => {
    const { api, asked } = asking(() => Promise.resolve({ volume: "Backup", freeBytes: GB }));
    const state = createRoot(() => createFreeSpace(api, () => ({ directory: "/tmp/dl", queue: "q1" }), () => ""));
    expect(state()).toEqual({ kind: "checking" });

    await settle();

    expect(asked).toEqual([{ directory: "/tmp/dl", queue: "q1" }]);
    expect(state()).toEqual(known(GB));
  });

  it("shows no figure for a folder on another machine, which the engine never measures", async () => {
    const { api } = asking(() => Promise.resolve({ freeBytes: null, reason: "networkPath" }));
    const state = createRoot(() => createFreeSpace(api, () => ({ directory: "//nas/share" }), () => ""));

    await settle();

    expect(state()).toEqual({ kind: "unavailable" });
    expect(shortage(totalOf([sized("https://a.example/1", GB)]), state())).toBeUndefined();
  });

  it("asks again when the checked rows change", async () => {
    const { api, asked } = asking(() => Promise.resolve({ volume: "Backup", freeBytes: GB }));
    const [checked, setChecked] = createSignal("a");
    createRoot(() => createFreeSpace(api, () => ({}), checked));
    await settle();

    setChecked("a\nb");
    await new Promise((done) => setTimeout(done, 350));

    expect(asked).toHaveLength(2);
  });

  it("keeps the latest answer when an earlier one arrives late", async () => {
    const slow: Array<() => void> = [];
    const { api } = asking((params) => new Promise((done) => slow.push(() => done({ volume: params.directory ?? "", freeBytes: 1 }))));
    const [folder, setFolder] = createSignal("/first");
    const state = createRoot(() => createFreeSpace(api, () => ({ directory: folder() }), () => ""));
    await settle();
    setFolder("/second");
    await new Promise((done) => setTimeout(done, 350));

    slow[1]?.();
    await settle();
    slow[0]?.();
    await settle();

    expect(state()).toEqual({ kind: "known", space: { volume: "/second", freeBytes: 1 } });
  });

  it("reports why the engine could not say, and asks nothing when the folder is not a path", async () => {
    const { api, asked } = asking(() => Promise.reject(new EngineError({ code: 1301, message: MISSING, data: { kind: "storage", storage: "not_found" } })));
    const failed = createRoot(() => createFreeSpace(api, () => ({ directory: "/nowhere" }), () => ""));
    const invalid = createRoot(() => createFreeSpace(api, () => undefined, () => ""));

    await settle();

    expect(failed()).toEqual({ kind: "unavailable", reason: MISSING });
    expect(invalid()).toEqual({ kind: "unavailable" });
    expect(asked).toEqual([{ directory: "/nowhere" }]);
  });
});
