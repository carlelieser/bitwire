import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { type AddInput, type JobAddParams } from "../engine/rpc.gen";
import { type Call, fakeApi, type Intercept } from "../request/fakeApi";
import { createAddForm } from "./form";
import { checking } from "./model";
import { MAX_ADD_BYTES, MAX_ADD_ROWS, submit } from "./submit";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

/** `count` distinct links of about `bytes` each. */
function links(count: number, bytes = 40): string[] {
  const pad = "x".repeat(Math.max(0, bytes - 40));
  return Array.from({ length: count }, (_, index) => `https://files.example/${index}.bin?p=${pad}`);
}

const adds = (calls: Call[]) => calls.filter(([method]) => method === "job.add").map(([, params]) => params as JobAddParams);
const sizeOf = (inputs: readonly AddInput[]) => new TextEncoder().encode(JSON.stringify(inputs)).length;

/** The engine refusing the `nth` `job.add` (from 0) as it does a row's option, naming `inputs[row]`. */
function refusingAdd(nth: number, row: number): Intercept {
  let seen = 0;
  return (method) => {
    if (method !== "job.add") {
      return undefined;
    }
    seen += 1;
    const data = { kind: "invalid_input", field: "userAgent", path: `inputs[${row}].options.userAgent` };
    return seen - 1 === nth ? new EngineError({ code: 1104, message: "the engine's own words", data: data as never }) : undefined;
  };
}

describe("submit over what one call takes", () => {
  it("adds 10,000 links of 2 KiB in calls that each fit, and reports every job once", async () => {
    const { api, calls } = await fakeApi("empty");
    const rows = links(10_000, 2048);

    const added = await submit(api, { entries: rows.map((input) => checking(input)), folder: "", isPaused: false });

    const sent = adds(calls);
    expect(sent.length).toBeGreaterThan(1);
    expect(sent.every((call) => sizeOf(call.inputs) <= MAX_ADD_BYTES)).toBe(true);
    expect(sent.flatMap((call) => call.inputs)).toEqual(rows);
    expect(added.jobs.map((job) => job.input)).toEqual(rows);
    expect((await api.jobCounts()).all).toBe(10_000);
  });

  it("sends at most 10,000 rows a call", async () => {
    const { api, calls } = await fakeApi("empty");

    await submit(api, { entries: links(25_000).map((input) => checking(input)), folder: "", isPaused: false });

    expect(adds(calls).map((call) => call.inputs.length)).toEqual([MAX_ADD_ROWS, MAX_ADD_ROWS, 5_000]);
  });

  it("pauses every job of a large add paused, and reports them paused", async () => {
    const { api, calls } = await fakeApi("empty");

    const added = await submit(api, { entries: links(2_500).map((input) => checking(input)), folder: "", isPaused: true });

    expect(calls.filter(([method]) => method === "job.pause").map(([, params]) => (params as { ids: string[] }).ids.length)).toEqual([1_000, 1_000, 500]);
    expect(added.jobs).toHaveLength(2_500);
    expect(added.jobs.every((job) => job.state === "paused")).toBe(true);
  });
});

describe("a refused later call", () => {
  it("leaves the jobs of the calls before it paused, for Add paused", async () => {
    const { api } = await fakeApi("empty", refusingAdd(1, 0));

    const sent = submit(api, { entries: links(15_000).map((input) => checking(input)), folder: "", isPaused: true });

    await expect(sent).rejects.toMatchObject({ sent: { length: MAX_ADD_ROWS } });
    expect((await api.jobCounts()).states).toEqual([{ state: "paused", count: MAX_ADD_ROWS }]);
  });

  async function refusedForm() {
    const { api, calls } = await fakeApi("empty", refusingAdd(1, 3));
    const rows = links(10_000, 2048);
    const form = createRoot(() => createAddForm(api, rows.join("\n"), () => undefined));
    await vi.advanceTimersByTimeAsync(0);
    return { api, calls, form, rows };
  }

  it("leaves the dialog with the rows not added, the refusal on the row it names", async () => {
    const { calls, form, rows } = await refusedForm();

    expect(await form.send(false, async () => undefined)).toBeUndefined();

    const [first, refused] = adds(calls);
    const rest = rows.slice(first?.inputs.length);
    expect(refused?.inputs).toEqual(rest);
    expect(form.entries().map((entry) => entry.input)).toEqual(rest);
    expect(form.entries().filter((entry) => entry.status.kind === "refused").map((entry) => [entry.input, Object.keys(entry.refusals)])).toEqual([[rest[3], ["userAgent"]]]);
  });

  it("adds nothing twice when added again", async () => {
    const { api, calls, form, rows } = await refusedForm();
    await form.send(false, async () => undefined);
    const [first] = adds(calls);

    await form.send(false, async () => undefined);

    const again = adds(calls).slice(2);
    expect(again.flatMap((call) => call.inputs)).toEqual(rows.slice(first?.inputs.length));
    expect((await api.jobCounts()).all).toBe(10_000);
  });
});
