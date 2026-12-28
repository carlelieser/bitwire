import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi, type ErrorData, type JobUpdateParams, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { AUTOMATIC } from "../category/match";
import { categoryRefused } from "../category/refusal";
import { fieldsFor, isMixed, problems, refusal, remainingBytes, save, saveRefusal, spaceWarning, startValue, updates } from "./model";

const job = (id: string, more: Partial<JobView> = {}): JobView =>
  ({ id, name: `${id}.zip`, directory: "/downloads", queue: "q1", state: "paused", completedBytes: 0, ...more }) as JobView;

describe("fieldsFor", () => {
  it("offers every field for one job, its category alone for a finished one, and folder and queue for several", () => {
    expect(fieldsFor([job("a")])).toEqual(["name", "folder", "queue", "category", "checksum"]);
    expect(fieldsFor([job("a", { state: "complete" })])).toEqual(["category"]);
    expect(fieldsFor([job("a"), job("b")])).toEqual(["folder", "queue"]);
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

describe("checksum", () => {
  const SHA256 = "a".repeat(64);
  const withChecksum = (more: Partial<JobView> = {}) =>
    job("a", { checksums: [{ algorithm: "sha256", expected: SHA256, origin: "user", status: "unverified", isWeak: false }, { algorithm: "md5", expected: "b".repeat(32), origin: "header", status: "unverified", isWeak: true }], ...more });

  it("starts with the checksum the user gave, as algorithm:hex, and no other", () => {
    expect(startValue([withChecksum()], "checksum")).toBe(`sha256:${SHA256}`);
    expect(startValue([job("a", { checksums: [{ algorithm: "md5", expected: "b".repeat(32), origin: "header", status: "unverified", isWeak: true }] })], "checksum")).toBe("");
    expect(startValue([job("a")], "checksum")).toBe("");
  });

  it("sends a typed checksum, trimmed", () => {
    expect(updates([job("a")], { checksum: ` sha1:${"c".repeat(40)} ` })).toEqual([{ id: "a", checksum: `sha1:${"c".repeat(40)}` }]);
  });

  it("sends null when the field is cleared, and nothing when there was none to clear", () => {
    expect(updates([withChecksum()], { checksum: "  " })).toEqual([{ id: "a", checksum: null }]);
    expect(updates([job("a")], { checksum: "" })).toEqual([]);
  });

  it("sends nothing when the text is what the job has", () => {
    expect(updates([withChecksum()], { checksum: `sha256:${SHA256}` })).toEqual([]);
  });

  it("sends it along with other changes in one call", () => {
    expect(updates([job("a")], { name: "b.zip", checksum: "d".repeat(32) })).toEqual([{ id: "a", name: "b.zip", checksum: "d".repeat(32) }]);
  });

  it("leaves it out for several jobs", () => {
    expect(updates([job("a"), job("b")], { checksum: "d".repeat(32), queue: "q2" })).toEqual([{ id: "a", queue: "q2" }, { id: "b", queue: "q2" }]);
  });

  it("blocks saving a text the engine would refuse", () => {
    expect(problems({ checksum: "abc" })).toEqual({ checksum: "Not a recognized checksum (MD5, SHA-1, SHA-256, SHA-512, BLAKE3)." });
    expect(problems({ checksum: "" })).toEqual({});
    expect(problems({ checksum: "d".repeat(32) })).toEqual({});
  });

  it("shows a refusal under the checksum when only it changed", () => {
    const unrecognized = refused('"x" is not a recognized checksum', { kind: "invalid_input" });

    expect(refusal({ checksum: "x" }, unrecognized)).toEqual({ field: "checksum", text: '"x" is not a recognized checksum.' });
    expect(refusal({ checksum: "x", queue: "q2" }, unrecognized).field).toBe("checksum");
    expect(refusal({ checksum: "x", name: "b" }, unrecognized).field).toBe("sheet");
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

function refused(message: string, data: ErrorData): EngineError {
  const codes: Partial<Record<ErrorData["kind"], number>> = { invalid_input: 1104, storage: 1301, not_found: 1101 };
  return new EngineError({ code: codes[data.kind] ?? -32603, message, data });
}

const TAKEN = refused("a file named b.zip already exists in this folder", { kind: "invalid_input", takenName: "b.zip" });

describe("refusal", () => {
  it("words a taken name from the name the engine sends, under the name when only the name changed", () => {
    const found = refusal({ name: "b.zip" }, TAKEN);

    expect(found).toEqual({ field: "name", text: "A file named b.zip already exists in this folder." });
  });

  it("says Bitwire can't write to the folder, under the folder, when the engine is denied it", () => {
    const denied = refused("relocate failed for /x/a.zip: permission denied", { kind: "storage", storage: "permission_denied" });

    expect(refusal({ folder: "/x" }, denied)).toEqual({ field: "folder", text: "Bitwire can't write to this folder." });
  });

  it("words a folder the engine refuses by its rule, under the folder, whatever else changed", () => {
    const rule = { kind: "invalid_input", field: "directory", rule: { name: "notWritable" } } as const;
    const locked = refused("folder /x is not writable", rule);
    const words = "Choose a folder that exists and that Bitwire can save to.";

    expect(refusal({ folder: "/x" }, locked)).toEqual({ field: "folder", text: words });
    expect(refusal({ folder: "/x", name: "b.zip" }, locked)).toEqual({ field: "folder", text: words });
  });

  it("words a folder that is no full path by its rule", () => {
    const relative = refused("folder x is not absolute", { kind: "invalid_input", field: "directory", rule: { name: "notAbsolute" } });

    expect(refusal({ folder: "x" }, relative)).toEqual({ field: "folder", text: "Enter a full folder path." });
  });

  it("shows any other refused check under the field that changed, as the engine wrote it, ending the sentence", () => {
    const bad = refused('"a/b" is not a file name', { kind: "invalid_input" });
    const relative = refused("downloads/x is not a full folder path.", { kind: "invalid_input" });

    expect(refusal({ name: "a/b" }, bad)).toEqual({ field: "name", text: '"a/b" is not a file name.' });
    expect(refusal({ folder: "downloads/x" }, relative)).toEqual({ field: "folder", text: "downloads/x is not a full folder path." });
  });

  it("shows a folder Bitwire can't write to at the top when only the name changed", () => {
    const denied = refused("relocate failed for /x/b.zip: permission denied", { kind: "storage", storage: "permission_denied" });

    expect(refusal({ name: "b.zip" }, denied)).toEqual({ field: "sheet", text: "Couldn't move the file: Bitwire can't write to this folder." });
  });

  it("shows a name taken in the new folder at the top when only the folder changed", () => {
    expect(refusal({ folder: "/x" }, TAKEN)).toEqual({ field: "sheet", text: "Couldn't move the file: a file named b.zip already exists in this folder." });
  });

  it("shows a refusal at the top as a failed move when several fields changed", () => {
    expect(refusal({ name: "b.zip", folder: "/x" }, TAKEN)).toEqual({ field: "sheet", text: "Couldn't move the file: a file named b.zip already exists in this folder." });
  });

  it("shows a move that failed at the top, with the engine's reason as written", () => {
    const gone = refused("relocate failed for /old/a.zip: no such file", { kind: "storage", storage: "not_found" });

    expect(refusal({ folder: "/x" }, gone)).toEqual({ field: "sheet", text: "Couldn't move the file: relocate failed for /old/a.zip: no such file." });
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

describe("category", () => {
  const sorted = (more: Partial<JobView> = {}) => job("a", { category: "video", isCategoryChosen: false, ...more });
  const chosen = sorted({ category: "documents", isCategoryChosen: true });

  it("starts as Automatic for a job the rules sorted, and as its category for one chosen by hand", () => {
    expect([startValue([sorted()], "category"), startValue([chosen], "category")]).toEqual([AUTOMATIC, "documents"]);
  });

  it("sends the category chosen, null for Automatic, and nothing for what the job has", () => {
    expect(updates([sorted()], { category: "archives" })).toEqual([{ id: "a", category: "archives" }]);
    expect(updates([chosen], { category: AUTOMATIC })).toEqual([{ id: "a", category: null }]);
    expect(updates([chosen], { category: "documents" })).toEqual([]);
    expect(updates([sorted()], { category: AUTOMATIC })).toEqual([]);
  });

  it("sends a chosen category the rules would give as chosen", () => {
    expect(updates([sorted()], { category: "video" })).toEqual([{ id: "a", category: "video" }]);
  });

  it("shows the engine's refusal of a category under the field, whatever else changed", () => {
    const unknown = refused("category is not a category", { kind: "invalid_input", field: "category", path: "category" });

    expect(saveRefusal({ category: "gone" }, unknown)).toEqual({ field: "category", text: categoryRefused() });
    expect(saveRefusal({ name: "b.zip", category: "gone" }, unknown)).toEqual({ field: "category", text: categoryRefused() });
  });

  it("does not call a failed category change a failed move", () => {
    const failed = refused("database is locked", { kind: "storage", storage: "other" });

    expect(saveRefusal({ category: "archives" }, failed)).toEqual({ field: "sheet", text: "Couldn't save the changes: database is locked." });
    expect(refusal({ name: "b.zip", category: "archives" }, TAKEN)).toEqual({ field: "name", text: "A file named b.zip already exists in this folder." });
  });

  it("says a full disk under Bitwire's data at the top of the sheet, whatever changed", () => {
    const full = refused("Macintosh HD, where Bitwire keeps its data, is full", { kind: "storage", storage: "no_space", volume: "Macintosh HD" });
    const text = "Couldn't save the changes: Macintosh HD, where Bitwire keeps its data, is full. Free some space, then try again.";

    expect(saveRefusal({ name: "b.zip" }, full)).toEqual({ field: "sheet", text });
    expect(saveRefusal({ category: "archives" }, full)).toEqual({ field: "sheet", text });
  });
});
