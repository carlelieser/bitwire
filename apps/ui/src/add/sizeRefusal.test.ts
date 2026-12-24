import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import type { JobAddParams } from "../engine/rpc.gen";
import { fakeApi, type Intercept } from "../request/fakeApi";
import { createAddForm } from "./form";
import { LINK_TOO_LONG, MAX_INPUT_BYTES } from "./model";
import type { Limits } from "./submit";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const SMALL: Limits = { maxRows: 3, maxBytes: 1024 * 1024, maxIds: 2 };
const links = (count: number) => Array.from({ length: count }, (_, index) => `https://files.example/${index}.bin`);
const send = (form: ReturnType<typeof createAddForm>) => form.send(false, async () => undefined);

/** A dialog of `rows` over the fake engine, its probes answered. */
async function dialogOf(rows: readonly string[], intercept?: Intercept) {
  const { api, calls } = await fakeApi("empty", intercept);
  const form = createRoot(() => createAddForm(api, rows.join("\n"), { findJob: () => undefined, limits: SMALL }));
  await vi.advanceTimersByTimeAsync(0);
  return { api, calls, form };
}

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
