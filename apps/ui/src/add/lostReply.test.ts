import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import type { JobAddParams } from "../engine/rpc.gen";
import { type Call, fakeApi, type Intercept } from "../request/fakeApi";
import { createAddForm } from "./form";
import { LINK_TOO_LONG, MAX_INPUT_BYTES, toAdd } from "./model";
import type { Limits } from "./submit";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const SMALL: Limits = { maxRows: 3, maxBytes: 1024 * 1024, maxIds: 2 };
const links = (count: number) => Array.from({ length: count }, (_, index) => `https://files.example/${index}.bin`);
const adds = (calls: Call[]) => calls.filter(([method]) => method === "job.add").map(([, params]) => params as JobAddParams);
const send = (form: ReturnType<typeof createAddForm>) => form.send(false, async () => undefined);

/** A dialog of `rows` over the fake engine, its probes answered. */
async function dialogOf(rows: readonly string[], intercept?: Intercept) {
  const { api, calls, transport } = await fakeApi("empty", intercept);
  const form = createRoot(() => createAddForm(api, rows.join("\n"), { findJob: () => undefined, limits: SMALL }));
  await vi.advanceTimersByTimeAsync(0);
  return { api, calls, transport, form };
}

describe("an add whose reply is lost after the engine stored it", () => {
  it("asks again which of the call's rows the engine has before sending any again", async () => {
    const rows = links(5);
    const { calls, transport, form } = await dialogOf(rows);
    transport.loseReplies("job.add", 2);

    expect(await send(form)).toBeUndefined();

    // The first call's reply was lost, so the add stops there; its three rows are asked about, 500 a question.
    expect(calls.filter(([method]) => method === "job.add" || method === "job.checkDuplicates").map(([method]) => method)).toEqual(["job.add", "job.checkDuplicates"]);
    expect(calls.find(([method]) => method === "job.checkDuplicates")?.[1]).toEqual({ inputs: rows.slice(0, 3) });
  });

  it("puts each row the engine has back to a choice, set to Skip, saying so, so Download adds nothing twice", async () => {
    const rows = links(5);
    const { api, calls, transport, form } = await dialogOf(rows);
    transport.loseReplies("job.add");

    await send(form);

    const lost = form.entries().filter((entry) => entry.isAfterLostReply === true);
    expect(lost.map((entry) => [entry.input, entry.duplicate?.choice, entry.duplicate?.of.state])).toEqual(rows.slice(0, 3).map((input) => [input, "skip", "queued"]));
    expect(form.failure()).toBe("The engine connection closed before the add was answered. 3 rows are already in downloads; choose what to do with each.");
    expect(toAdd(form.entries()).map((entry) => entry.input)).toEqual(rows.slice(3));

    await send(form);

    expect(adds(calls).slice(1).flatMap((call) => call.inputs)).toEqual(rows.slice(3));
    expect((await api.jobCounts()).all).toBe(5);
  });

  it("sends a row again once the person chooses to add it again", async () => {
    const { calls, transport, form } = await dialogOf(links(1));
    transport.loseReplies("job.add");
    await send(form);
    const [row] = form.entries();

    form.choose(row?.input ?? "", "add");

    expect(form.entries()[0]?.isAfterLostReply).toBe(false);
    await send(form);
    expect(adds(calls).at(-1)).toMatchObject({ inputs: [row?.input], onDuplicate: "add" });
  });

  it("unchecks the call's rows when the engine can't be asked either", async () => {
    let isDown = false;
    const rows = links(4);
    const { transport, form } = await dialogOf(rows, (method) => (isDown && method === "job.checkDuplicates" ? new LinkError({ kind: "notConnected" }) : undefined));
    transport.loseReplies("job.add");
    isDown = true;

    await send(form);

    expect(form.entries().map((entry) => [entry.isChecked, entry.isAfterLostReply === true])).toEqual([
      [false, true],
      [false, true],
      [false, true],
      [true, false],
    ]);
    expect(form.failure()).toBe("The engine connection closed before the add was answered, and Bitwire couldn't check what it added. The 3 rows it may have added are unchecked; check them to send them again.");
  });
});

describe("a row too large to send", () => {
  it("is unchecked with the reason on it, when its call held it alone, and the other rows go", async () => {
    const rows = links(4);
    const tooLarge = new LinkError({ kind: "tooLarge", bytes: 17 * 1024 * 1024, limit: 16 * 1024 * 1024 });
    const { api, form } = await dialogOf(rows, (method, params) => (method === "job.add" && (params as JobAddParams).inputs.length === 1 ? tooLarge : undefined));

    await send(form);

    const last = form.entries().find((entry) => entry.input === rows[3]);
    expect([last?.isChecked, last?.sizeRefusal]).toEqual([false, tooLarge.message]);
    expect(form.failure()).toBeNull();
    expect(form.canSubmit()).toBe(false);
    expect((await api.jobCounts()).all).toBe(3);
  });

  it("is in the alert when its call held several rows", async () => {
    const tooLarge = new LinkError({ kind: "tooLarge", bytes: 17 * 1024 * 1024, limit: 16 * 1024 * 1024 });
    const { form } = await dialogOf(links(2), (method) => (method === "job.add" ? tooLarge : undefined));

    await send(form);

    expect(form.failure()).toBe(tooLarge.message);
    expect(form.entries().every((entry) => entry.sizeRefusal === undefined)).toBe(true);
  });

  it("is a link longer than the engine takes: never probed or sent, and Download held while it is checked", async () => {
    const long = `https://files.example/${"a".repeat(MAX_INPUT_BYTES)}`;
    const atBound = `https://files.example/${"b".repeat(MAX_INPUT_BYTES - 22)}`;
    const { calls, form } = await dialogOf([long, atBound]);

    expect(form.entries().map((entry) => [entry.isChecked, entry.sizeRefusal])).toEqual([
      [false, LINK_TOO_LONG],
      [true, undefined],
    ]);
    expect(calls.filter(([method]) => method === "job.probe").map(([, params]) => (params as { input: string }).input)).toEqual([atBound]);

    form.toggle(long);

    expect(form.entries()[0]?.sizeRefusal).toBe(LINK_TOO_LONG);
    expect(form.canSubmit()).toBe(false);
  });
});
