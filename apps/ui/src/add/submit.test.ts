import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import type { JobAddParams, JobEvent, JobListParams } from "../engine/rpc.gen";
import { type Call, fakeApi, type Intercept, type Reply } from "../request/fakeApi";
import { inputBytes } from "./chunks";
import { createAddForm } from "./form";
import { checking, type DuplicateChoice, type Entry } from "./model";
import { addNotice } from "./notices";
import { DEFAULT_LIMITS, type Limits, MAX_ADD_BYTES, MAX_ADD_ROWS, submit } from "./submit";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const MEBIBYTE = 1024 * 1024;

/** Small bounds, so every bound is reached with a few rows. */
const SMALL: Limits = { maxRows: 3, maxBytes: MEBIBYTE, maxIds: 2 };

const links = (count: number) => Array.from({ length: count }, (_, index) => `https://files.example/${index}.bin`);
const rowsOf = (inputs: readonly string[]) => inputs.map((input) => checking(input));

const adds = (calls: Call[]) => calls.filter(([method]) => method === "job.add").map(([, params]) => params as JobAddParams);
const inputText = (input: unknown) => (typeof input === "string" ? input : (input as { input: string }).input);
const methods = (calls: Call[]) => calls.map(([method]) => method);
const sizeOf = (value: unknown) => new TextEncoder().encode(JSON.stringify(value)).length;

function failingAdd(nth: number, error: Error): Intercept {
  let seen = 0;
  return (method) => {
    if (method !== "job.add") {
      return undefined;
    }
    seen += 1;
    return seen - 1 === nth ? error : undefined;
  };
}

const refusingAddWith = (nth: number, data: object) => failingAdd(nth, new EngineError({ code: 1104, message: "the engine's own words", data: data as never }));

const refusingAdd = (nth: number, row: number) => refusingAddWith(nth, { kind: "invalid_input", field: "userAgent", path: `inputs[${row}].options.userAgent` });

const unlisted: Reply = ([method], reply) => (method === "job.add" ? { ...(reply as object), jobs: [] } : reply);

describe("the bounds the dialog sends within", () => {
  it("are the engine's: 10,000 rows and 12 MiB a call, 1,000 ids a read, under a 16 MiB message", () => {
    expect(DEFAULT_LIMITS).toEqual({ maxRows: MAX_ADD_ROWS, maxBytes: MAX_ADD_BYTES, maxIds: 1_000 });
    expect([MAX_ADD_ROWS, MAX_ADD_BYTES]).toEqual([10_000, 12 * MEBIBYTE]);
    // What a call holds besides its inputs (its options, the call's own frame) is bounded well within the 4 MiB left.
    expect(16 * MEBIBYTE - MAX_ADD_BYTES).toBe(4 * MEBIBYTE);
  });

  it("measure a call's inputs as the call sends them", () => {
    const inputs = ["https://a.example/1", { input: "https://a.example/2", name: "ü.bin" }];

    expect(inputs.reduce((sum, input) => sum + inputBytes(input), 0) + 1).toBe(sizeOf(inputs));
  });
});

describe("submit over what one call takes", () => {
  it("sends at most so many rows a call, in order, and reports every job once", async () => {
    const { api, calls } = await fakeApi("empty");
    const rows = links(7);

    const added = await submit(api, { entries: rowsOf(rows), folder: "", isPaused: false, limits: SMALL });

    expect(adds(calls).map((call) => call.inputs.map(inputText))).toEqual([rows.slice(0, 3), rows.slice(3, 6), rows.slice(6)]);
    expect(added.jobs.map((job) => job.input)).toEqual(rows);
    expect(added.ids).toEqual(added.jobs.map((job) => job.id));
  });

  it("sends at most so many bytes of rows a call", async () => {
    const { api, calls } = await fakeApi("empty");
    const rows = links(5);
    const maxBytes = inputBytes(rows[0] as string) * 2 + 120;

    await submit(api, { entries: rowsOf(rows), folder: "", isPaused: false, limits: { ...SMALL, maxRows: 100, maxBytes } });

    const sent = adds(calls);
    expect(sent.map((call) => call.inputs.length)).toEqual([2, 2, 1]);
    expect(sent.every((call) => call.inputs.reduce((sum, input) => sum + inputBytes(input), 0) <= maxBytes)).toBe(true);
  });

  it("keeps each way of treating a duplicate to calls of its own, each over the cap split in order", async () => {
    const { api, calls } = await fakeApi("empty");
    const rows = links(8);
    const choices: DuplicateChoice[] = ["replace", "skip", "add", "replace", "skip", "replace", "add", "replace"];
    const entries = rows.map((input, index): Entry => ({ ...checking(input), duplicate: { of: { id: `old${index}`, state: "complete" }, choice: choices[index] as DuplicateChoice } }));

    await submit(api, { entries: [...entries, ...rowsOf(links(10).slice(8))], folder: "", isPaused: false, limits: SMALL });

    const sent = adds(calls).map((call) => [call.onDuplicate, call.inputs.map(inputText)]);
    expect(sent).toEqual([
      ["skip", ["https://files.example/8.bin", "https://files.example/9.bin"]],
      ["replace", [rows[0], rows[3], rows[5]]],
      ["replace", [rows[7]]],
      ["add", [rows[2], rows[6]]],
    ]);
  });
});

describe("Add paused", () => {
  it("adds every call's jobs paused in that call, and pauses nothing after", async () => {
    const { api, calls } = await fakeApi("empty");

    const added = await submit(api, { entries: rowsOf(links(7)), folder: "", isPaused: true, limits: SMALL });

    expect(adds(calls).map((call) => call.options?.start)).toEqual(["paused", "paused", "paused"]);
    expect(methods(calls)).not.toContain("job.pause");
    expect(added.jobs.map((job) => job.state)).toEqual(Array(7).fill("paused"));
  });

  it("starts no job, though the queue starts each job the moment it is stored queued", async () => {
    const { api, engine } = await fakeApi("empty");
    const started: string[] = [];
    engine.bus.listen(({ method, params }) => method === "job.added" && (params as JobEvent).job.state === "queued" && started.push((params as JobEvent).job.id));

    await submit(api, { entries: rowsOf(links(7)), folder: "", isPaused: true, limits: SMALL });

    expect(started).toEqual([]);
    expect((await api.jobCounts()).states).toEqual([{ state: "paused", count: 7 }]);
  });

  it("leaves a Download unpaused without asking for it", async () => {
    const { api, calls } = await fakeApi("empty");

    await submit(api, { entries: rowsOf(links(2)), folder: "", isPaused: false, limits: SMALL });

    expect(adds(calls).map((call) => call.options?.start)).toEqual([undefined]);
  });
});

describe("reading back the views the answers did not list", () => {
  it("reads them by id, at most so many a read, following a page that ends before its ids", async () => {
    // Each page ends after one view, as a page ends early for its bytes.
    const cutShort: Reply = (call, reply, send) => (call[0] === "job.list" ? send("job.list", { ...(call[1] as JobListParams), limit: 1 }) : unlisted(call, reply, send));
    const { api, calls } = await fakeApi("empty", undefined, cutShort);
    const rows = links(5);

    const added = await submit(api, { entries: rowsOf(rows), folder: "", isPaused: false, limits: SMALL });

    expect(added.jobs.map((job) => job.input)).toEqual(rows);
    const reads = calls.filter(([method]) => method === "job.list").map(([, params]) => params as JobListParams);
    const rowOf = (id: string) => added.ids.indexOf(id);
    expect(reads.map((read) => [read.ids?.map(rowOf), read.cursor !== undefined])).toEqual([
      [[0, 1], false],
      [[0, 1], true],
      [[2, 3], false],
      [[2, 3], true],
      [[4], false],
    ]);
  });

  it("is still an add when the read fails: every id, the views it has, and the count to say", async () => {
    const failRead: Intercept = (method) => (method === "job.list" ? new Error("read failed") : undefined);
    const { api } = await fakeApi("empty", failRead, unlisted);

    const added = await submit(api, { entries: rowsOf(links(5)), folder: "", isPaused: true, limits: SMALL });

    expect(added.ids).toHaveLength(5);
    expect(added.jobs).toEqual([]);
    expect(addNotice(added)).toBe("Added 5 downloads.");
    expect((await api.jobCounts()).states).toEqual([{ state: "paused", count: 5 }]);
  });

  it("says nothing more when every view was read", async () => {
    const { api } = await fakeApi("empty");

    expect(addNotice(await submit(api, { entries: rowsOf(links(2)), folder: "", isPaused: false, limits: SMALL }))).toBeUndefined();
  });
});

describe("a refused later call", () => {
  it("leaves the jobs of the calls before it paused, for Add paused", async () => {
    const { api } = await fakeApi("empty", refusingAdd(1, 0));

    const sent = submit(api, { entries: rowsOf(links(7)), folder: "", isPaused: true, limits: SMALL });

    await expect(sent).rejects.toMatchObject({ sent: { length: 3 }, failed: { length: 3 } });
    expect((await api.jobCounts()).states).toEqual([{ state: "paused", count: 3 }]);
  });

  async function refusedForm() {
    const { api, calls } = await fakeApi("empty", refusingAdd(1, 1));
    const rows = links(7);
    const form = createRoot(() => createAddForm(api, rows.join("\n"), { limits: SMALL }));
    await vi.advanceTimersByTimeAsync(0);
    return { api, calls, form, rows };
  }

  it("leaves the dialog with the rows not added, the refusal on the row it names", async () => {
    const { calls, form, rows } = await refusedForm();

    expect(await form.send(false, async () => undefined)).toBeUndefined();

    const [, refused] = adds(calls);
    expect(refused?.inputs.map(inputText)).toEqual(rows.slice(3, 6));
    expect(form.entries().map((entry) => entry.input)).toEqual(rows.slice(3));
    expect(form.entries().filter((entry) => entry.status.kind === "refused").map((entry) => [entry.input, Object.keys(entry.refusals)])).toEqual([[rows[4], ["userAgent"]]]);
  });

  it("holds the row a later call's path refusal names refused, in the window's words", async () => {
    const tooLong = { kind: "invalid_input", field: "directory", path: "inputs[1]", size: { bytes: 40_000, maxBytes: 32_767 } };
    const { api } = await fakeApi("empty", refusingAddWith(1, tooLong));
    const rows = links(7);
    const form = createRoot(() => createAddForm(api, rows.join("\n"), { limits: SMALL }));
    await vi.advanceTimersByTimeAsync(0);

    expect(await form.send(false, async () => undefined)).toBeUndefined();

    expect(form.entries().filter((entry) => form.paths.isRefused(entry)).map((entry) => entry.input)).toEqual([rows[4]]);
    expect(form.failure()).toBeNull();
  });

  it("holds the row a later call's category refusal names refused, under its Category", async () => {
    const { api } = await fakeApi("empty", refusingAddWith(1, { kind: "invalid_input", field: "category", path: "inputs[1].category" }));
    const rows = links(7);
    const form = createRoot(() => createAddForm(api, rows.join("\n"), { limits: SMALL }));
    await vi.advanceTimersByTimeAsync(0);

    expect(await form.send(false, async () => undefined)).toBeUndefined();

    expect(form.entries().filter((entry) => entry.categoryRefusal !== undefined).map((entry) => entry.input)).toEqual([rows[4]]);
    expect(form.failure()).toBeNull();
  });

  it("unchecks the one row of a later call too large to send, saying why there", async () => {
    const { api } = await fakeApi("empty", failingAdd(2, new LinkError({ kind: "tooLarge", bytes: 17 * MEBIBYTE, limit: 16 * MEBIBYTE })));
    const rows = links(7);
    const form = createRoot(() => createAddForm(api, rows.join("\n"), { limits: SMALL }));
    await vi.advanceTimersByTimeAsync(0);

    expect(await form.send(false, async () => undefined)).toBeUndefined();

    expect(form.entries().filter((entry) => entry.sizeRefusal !== undefined).map((entry) => [entry.input, entry.isChecked])).toEqual([[rows[6], false]]);
    expect(form.failure()).toBeNull();
  });

  it("adds nothing twice when added again", async () => {
    const { api, calls, form, rows } = await refusedForm();
    await form.send(false, async () => undefined);

    await form.send(false, async () => undefined);

    expect(adds(calls).slice(2).flatMap((call) => call.inputs.map(inputText))).toEqual(rows.slice(3));
    expect((await api.jobCounts()).all).toBe(7);
  });
});

describe("a lost reply", () => {
  // The reply is thrown after the fake has taken the call, so the add has
  // happened and only its answer is lost.
  const makeLostFirstAdd = (): Reply => {
    let seen = false;
    return (call, reply) => {
      if (call[0] !== "job.add" || seen) {
        return reply;
      }
      seen = true;
      throw new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false });
    };
  };

  it("resends with the same key and adds a plain row once", async () => {
    const { api, calls } = await fakeApi("empty", undefined, makeLostFirstAdd());

    const added = await submit(api, { entries: rowsOf(links(1)), folder: "", isPaused: false });

    expect(added.ids).toHaveLength(1);
    expect((await api.jobCounts()).all).toBe(1);
    const sent = adds(calls);
    expect(sent).toHaveLength(2);
    expect(sent[0]?.inputs).toEqual(sent[1]?.inputs);
    expect((sent[0]?.inputs[0] as { key: string }).key).toMatch(/^[0-9a-f]{32}$/);
  });

  it("resends a Replace row with the same key and replaces exactly once", async () => {
    const { api, calls } = await fakeApi("empty", undefined, makeLostFirstAdd());
    const entry: Entry = { ...checking(links(1)[0] as string), duplicate: { of: { id: "old", state: "complete" }, choice: "replace" } };

    const added = await submit(api, { entries: [entry], folder: "", isPaused: false });

    expect(added.ids).toHaveLength(1);
    expect((await api.jobCounts()).all).toBe(1);
    expect(adds(calls)).toHaveLength(2);
  });

  it("resends an Add again row with the same key and adds it once", async () => {
    const { api, calls } = await fakeApi("empty", undefined, makeLostFirstAdd());
    const entry: Entry = { ...checking(links(1)[0] as string), duplicate: { of: { id: "old", state: "complete" }, choice: "add" } };

    const added = await submit(api, { entries: [entry], folder: "", isPaused: false });

    expect(added.ids).toHaveLength(1);
    expect((await api.jobCounts()).all).toBe(1);
    expect(adds(calls)).toHaveLength(2);
  });

  it("resends a call with batch step options with the same key", async () => {
    const { api, calls } = await fakeApi("empty", undefined, makeLostFirstAdd());

    const added = await submit(api, { entries: rowsOf(links(1)), folder: "", isPaused: false, callFields: () => ({ stepOptions: { "plugin:dev.gh/pack": { level: 7 } } }) });

    expect(added.ids).toHaveLength(1);
    expect(adds(calls)[0]?.inputs).toEqual(adds(calls)[1]?.inputs);
    expect(adds(calls)[0]?.options?.stepOptions).toEqual({ "plugin:dev.gh/pack": { level: 7 } });
  });
});
