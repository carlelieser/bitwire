import { describe, expect, it } from "vitest";

import { EngineApi, type JobUpdateParams, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { fieldsFor, isMixed, problems, refusal, remainingBytes, save, spaceWarning, startValue, updates } from "./model";

const job = (id: string, more: Partial<JobView> = {}): JobView =>
  ({ id, name: `${id}.zip`, directory: "/downloads", queue: "q1", state: "paused", completedBytes: 0, ...more }) as JobView;

describe("fieldsFor", () => {
  it("offers name, folder and queue for one job, and folder and queue for several", () => {
    expect(fieldsFor(1)).toEqual(["name", "folder", "queue"]);
    expect(fieldsFor(2)).toEqual(["folder", "queue"]);
  });
});

describe("startValue and isMixed", () => {
  it("start with the shared value", () => {
    const jobs = [job("a"), job("b")];

    expect(startValue(jobs, "folder")).toBe("/downloads");
    expect(isMixed(jobs, "folder")).toBe(false);
  });

  it("start empty and say Mixed when the jobs differ", () => {
    const jobs = [job("a", { queue: "q1" }), job("b", { queue: "q2" })];

    expect(startValue(jobs, "queue")).toBe("");
    expect(isMixed(jobs, "queue")).toBe(true);
  });

  it("start empty for a folder the job does not report", () => {
    expect(startValue([job("a", { directory: undefined })], "folder")).toBe("");
  });
});

describe("updates", () => {
  it("sends only the fields that changed", () => {
    expect(updates([job("a")], { name: "b.zip", folder: "/downloads" })).toEqual([{ id: "a", name: "b.zip" }]);
  });

  it("applies a folder and queue to every selected job and a name to none", () => {
    const jobs = [job("a"), job("b", { queue: "q2" })];

    expect(updates(jobs, { folder: " /movies ", queue: "q2", name: "x" })).toEqual([
      { id: "a", directory: "/movies", queue: "q2" },
      { id: "b", directory: "/movies" },
    ]);
  });

  it("skips jobs the draft leaves as they are", () => {
    expect(updates([job("a"), job("b", { queue: "q2" })], { queue: "q2" })).toEqual([{ id: "a", queue: "q2" }]);
    expect(updates([job("a")], {})).toEqual([]);
  });

  it("does not apply an emptied field", () => {
    expect(updates([job("a")], { name: "  ", folder: "" })).toEqual([]);
  });
});

describe("problems", () => {
  it("asks for a name and a full folder path", () => {
    expect(problems({ name: " ", folder: "downloads" })).toEqual({ name: "Enter a name.", folder: "Enter a full folder path." });
  });

  it("accepts untouched, absolute, and emptied fields", () => {
    expect(problems({})).toEqual({});
    expect(problems({ folder: "/movies" })).toEqual({});
    expect(problems({ folder: "" })).toEqual({});
  });
});

describe("refusal", () => {
  it("shows under the name when only the name changed", () => {
    const found = refusal({ name: "b.zip" }, new Error("engine error -32602: a file named b.zip already exists in this folder"));

    expect(found).toEqual({ field: "name", text: "A file named b.zip already exists in this folder." });
  });

  it("shows under the folder when only the folder changed", () => {
    expect(refusal({ folder: "/x" }, new Error("not writable")).field).toBe("folder");
  });

  it("shows at the top as a failed move when several fields changed", () => {
    expect(refusal({ name: "b", folder: "/x" }, "disk gone")).toEqual({ field: "sheet", text: "Couldn't move the file: Disk gone." });
  });
});

describe("save", () => {
  function api(answer: (params: JobUpdateParams) => Promise<unknown>) {
    const sent: JobUpdateParams[] = [];
    const transport = {
      call: (_method: string, params: JobUpdateParams) => {
        sent.push(params);
        return answer(params);
      },
    } as unknown as EngineTransport;
    return { api: new EngineApi(transport), sent };
  }

  it("updates each job in turn", async () => {
    const { api: engine, sent } = api(() => Promise.resolve({}));
    await save(engine, [{ id: "a", queue: "q2" }, { id: "b", queue: "q2" }]);

    expect(sent.map((params) => params.id)).toEqual(["a", "b"]);
  });

  it("stops at the first refusal", async () => {
    const { api: engine, sent } = api((params) => (params.id === "a" ? Promise.reject(new Error("taken")) : Promise.resolve({})));

    await expect(save(engine, [{ id: "a" }, { id: "b" }])).rejects.toThrow("taken");
    expect(sent.map((params) => params.id)).toEqual(["a"]);
  });
});

describe("space", () => {
  it("counts what the jobs still have to fetch", () => {
    expect(remainingBytes([job("a", { totalBytes: 100, completedBytes: 40 }), job("b", { totalBytes: undefined }), job("c", { totalBytes: 10, completedBytes: 20 })])).toBe(60);
  });

  it("warns when the volume has less room than that", () => {
    expect(spaceWarning({ volume: "Macintosh HD", freeBytes: 1_000_000 }, { bytes: 5_000_000, count: 1 }, 1000)).toBe("Macintosh HD has 1.0 MB free; this download needs 5.0 MB.");
    expect(spaceWarning({ volume: "Macintosh HD", freeBytes: 1_000_000 }, { bytes: 5_000_000, count: 3 }, 1000)).toBe("Macintosh HD has 1.0 MB free; these downloads need 5.0 MB.");
  });

  it("says nothing when there is room or the room is unknown", () => {
    expect(spaceWarning({ volume: "Macintosh HD", freeBytes: 5_000_000 }, { bytes: 5_000_000, count: 1 }, 1000)).toBeUndefined();
    expect(spaceWarning(undefined, { bytes: 5_000_000, count: 1 }, 1000)).toBeUndefined();
  });
});
