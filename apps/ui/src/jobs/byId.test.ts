import { describe, expect, it } from "vitest";

import type { JobView, ListResult } from "../engine/rpc.gen";
import { menuGroups, sizeLimit } from "./actions";
import { isWithinCap, MAX_BY_ID, overCapText, READ_RUN, readAllById, readExistingIds, readJobsById } from "./byId";
import { menuModel } from "./menuItems";

const job = (id: string) => ({ id, state: "failed", queue: "q" }) as JobView;

function engine(existing: readonly string[]) {
  const calls: { ids?: string[]; limit?: number; fields?: "ids" }[] = [];
  const api = {
    jobList: (params: { ids?: string[]; limit?: number; fields?: "ids" } = {}): Promise<ListResult> => {
      calls.push(params);
      const kept = (params.ids ?? []).filter((id) => existing.includes(id)).reverse();
      return Promise.resolve(params.fields === "ids" ? { jobs: [], ids: kept } : { jobs: kept.map(job) });
    },
  };
  return { api, calls };
}

describe("readJobsById", () => {
  it("asks for the ids, in the order given, and leaves out one that is gone", async () => {
    const { api, calls } = engine(["a", "b", "c"]);

    const jobs = await readJobsById(api, ["c", "gone", "a"]);

    expect(jobs.map((one) => one.id)).toEqual(["c", "a"]);
    expect(calls).toEqual([{ ids: ["c", "gone", "a"], limit: READ_RUN }]);
  });

  it("refuses more ids than one read takes, naming the count, and reads nothing", async () => {
    const { api, calls } = engine([]);
    const ids = Array.from({ length: MAX_BY_ID + 1 }, (_, index) => `j${index}`);

    await expect(readJobsById(api, ids)).rejects.toThrow("Reading 1,001 downloads by id: at most 1,000 at once");
    expect(calls).toEqual([]);
  });

  it("reads full views 250 ids at a time", async () => {
    const { api, calls } = engine([]);

    await readJobsById(api, Array.from({ length: 600 }, (_, index) => `j${index}`));

    expect(READ_RUN).toBe(250);
    expect(calls.map((call) => [call.ids?.length, call.limit])).toEqual([[250, 250], [250, 250], [100, 250]]);
  });

  it("follows a page cut short for its bytes to the end of its run, so no job reads as gone", async () => {
    const calls: { ids?: string[]; cursor?: string }[] = [];
    const api = {
      jobList: (params: { ids?: string[]; cursor?: string } = {}): Promise<ListResult> => {
        calls.push(params);
        const ids = params.ids ?? [];
        const rest = ids.slice(params.cursor === undefined ? 0 : ids.indexOf(params.cursor) + 1);
        const page = rest.slice(0, 2);
        const next = page.length < rest.length ? { nextCursor: page[page.length - 1] } : {};
        return Promise.resolve({ jobs: page.map(job), ...next });
      },
    };

    const jobs = await readJobsById(api, ["a", "b", "c", "d", "e"]);

    expect(jobs.map((one) => one.id)).toEqual(["a", "b", "c", "d", "e"]);
    expect(calls.map((call) => call.cursor)).toEqual([undefined, "b", "d"]);
  });

  it("reads nothing for no ids", async () => {
    const { api, calls } = engine([]);

    expect(await readJobsById(api, [])).toEqual([]);
    expect(calls).toEqual([]);
  });
});

describe("readAllById", () => {
  it("reads a long list, 1,000 ids at a time and each of those 250 at a time", async () => {
    const { api, calls } = engine([]);

    await readAllById(api, Array.from({ length: 2500 }, (_, index) => `j${index}`));

    expect(calls.map((call) => call.ids?.length)).toEqual([250, 250, 250, 250, 250, 250, 250, 250, 250, 250]);
  });
});

describe("readExistingIds", () => {
  it("asks for the ids alone, and answers those that still exist, in the order asked", async () => {
    const { api, calls } = engine(["a", "c", "e"]);

    const existing = await readExistingIds(api, ["e", "b", "a", "d", "c"]);

    expect(existing).toEqual(["e", "a", "c"]);
    expect(calls).toEqual([{ ids: ["e", "b", "a", "d", "c"], fields: "ids", limit: MAX_BY_ID }]);
  });

  it("refuses more ids than one read takes", async () => {
    const { api } = engine([]);

    await expect(readExistingIds(api, Array.from({ length: MAX_BY_ID + 1 }, (_, index) => `j${index}`))).rejects.toThrow("at most 1,000 at once");
  });
});

describe("the selection size an action that reads jobs works on", () => {
  const reading = ["copy", "open", "reveal", "edit", "restart"] as const;

  it("takes 1,000 selected downloads", () => {
    expect(isWithinCap(1000)).toBe(true);
    reading.forEach((action) => expect(sizeLimit(action, 1000)).toEqual({ isDisabled: false }));
  });

  it("disables each of Copy URL, Open, Reveal, Edit… and Re-download from 1,001, with the message", () => {
    reading.forEach((action) => expect(sizeLimit(action, 1001)).toEqual({ isDisabled: true, hint: overCapText() }));
    expect(overCapText()).toBe("Select at most 1,000 downloads for this.");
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
