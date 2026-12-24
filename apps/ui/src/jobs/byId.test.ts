import { describe, expect, it } from "vitest";

import type { JobView, ListResult } from "../engine/rpc.gen";
import { menuGroups, sizeLimit } from "./actions";
import { isWithinCap, MAX_BY_ID, OVER_CAP_TEXT, readAllById, readJobsById } from "./byId";
import { menuModel } from "./menuItems";

const job = (id: string) => ({ id, state: "failed", queue: "q" }) as JobView;

function engine(existing: readonly string[]) {
  const calls: { ids?: string[]; limit?: number }[] = [];
  const api = {
    jobList: (params: { ids?: string[]; limit?: number } = {}): Promise<ListResult> => {
      calls.push(params);
      return Promise.resolve({ jobs: (params.ids ?? []).filter((id) => existing.includes(id)).map(job).reverse() });
    },
  };
  return { api, calls };
}

describe("readJobsById", () => {
  it("asks for the ids, in the order given, and leaves out one that is gone", async () => {
    const { api, calls } = engine(["a", "b", "c"]);

    const jobs = await readJobsById(api, ["c", "gone", "a"]);

    expect(jobs.map((one) => one.id)).toEqual(["c", "a"]);
    expect(calls).toEqual([{ ids: ["c", "gone", "a"], limit: MAX_BY_ID }]);
  });

  it("refuses more ids than one read takes, naming the count, and reads nothing", async () => {
    const { api, calls } = engine([]);
    const ids = Array.from({ length: MAX_BY_ID + 1 }, (_, index) => `j${index}`);

    await expect(readJobsById(api, ids)).rejects.toThrow("Reading 1001 downloads by id: at most 1000 at once");
    expect(calls).toEqual([]);
  });

  it("reads nothing for no ids", async () => {
    const { api, calls } = engine([]);

    expect(await readJobsById(api, [])).toEqual([]);
    expect(calls).toEqual([]);
  });
});

describe("readAllById", () => {
  it("reads a long list a run of 1,000 at a time", async () => {
    const { api, calls } = engine([]);

    await readAllById(api, Array.from({ length: 2500 }, (_, index) => `j${index}`));

    expect(calls.map((call) => call.ids?.length)).toEqual([1000, 1000, 500]);
  });
});

describe("the selection size an action that reads jobs works on", () => {
  const reading = ["copy", "open", "reveal", "edit", "restart"] as const;

  it("takes 1,000 selected downloads", () => {
    expect(isWithinCap(1000)).toBe(true);
    reading.forEach((action) => expect(sizeLimit(action, 1000)).toEqual({ isDisabled: false }));
  });

  it("disables each of Copy URL, Open, Reveal, Edit… and Re-download from 1,001, with the message", () => {
    reading.forEach((action) => expect(sizeLimit(action, 1001)).toEqual({ isDisabled: true, hint: OVER_CAP_TEXT }));
    expect(OVER_CAP_TEXT).toBe("Select at most 1,000 downloads for this.");
  });

  it("leaves the actions that read nothing at any size", () => {
    (["pause", "resume", "retry", "cancel", "remove", "moveTop"] as const).forEach((action) => expect(sizeLimit(action, 1_000_000)).toEqual({ isDisabled: false }));
  });

  it("lists those menu items together, last but for Cancel and Remove, each described by one line that can't be chosen", () => {
    const rows = Array.from({ length: 1001 }, (_, index) => ({ job: { ...job(`j${index}`), state: "failed" as const }, speed: 0, connections: 0, revision: 0 }));
    const { groups } = menuModel(menuGroups(rows));

    const ids = (group: typeof groups[number] | undefined) => group?.map((item) => item.id);
    expect(ids(groups.at(-2))).toEqual(["restart", "copy", "edit", "cap-note"]);
    expect(ids(groups.at(-1))).toEqual(["cancel"]);
    const together = groups.find((group) => group.some((item) => item.id === "cap-note")) ?? [];
    expect(together.map((item) => [item.id, item.isUnavailable, item.describedBy, item.isNote])).toEqual([
      ["restart", true, "bw-menu-cap-note", undefined],
      ["copy", true, "bw-menu-cap-note", undefined],
      ["edit", true, "bw-menu-cap-note", undefined],
      ["cap-note", undefined, undefined, true],
    ]);
    expect(groups.flat().filter((item) => item.isNote === true).map((item) => item.label)).toEqual(["Select at most 1,000 downloads for these."]);
  });

  it("adds no line for a selection that fits", () => {
    const rows = [{ job: job("a"), speed: 0, connections: 0, revision: 0 }];

    expect(menuModel(menuGroups(rows)).groups.flat().some((item) => item.isNote === true || item.isUnavailable === true)).toBe(false);
  });
});
