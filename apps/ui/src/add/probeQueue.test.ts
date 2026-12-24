// The add dialog probes a few rows at a time, so a long paste never
// queues 10,000 calls on the engine's connection ahead of the window's own.

import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi } from "../engine/rpc.gen";
import { createAddForm } from "./form";
import { PROBE_DELAY_MS } from "./prober";
import { PROBES_AT_ONCE } from "./probeQueue";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const link = (index: number) => `https://files.example/f${index}.zip`;
const links = (count: number) => Array.from({ length: count }, (_, index) => link(index));

interface Probe {
  input: string;
  answer: () => void;
  fail: () => void;
}

/** An engine whose probes answer only when the test says so. */
function open(inputs: readonly string[]) {
  const sent: Probe[] = [];
  const out: Probe[] = [];
  const api = new EngineApi({
    call: (method, params) =>
      new Promise((resolve, reject) => {
        if (method !== "job.probe") {
          return;
        }
        const input = (params as { input: string }).input;
        const failure = new EngineError({ code: 1104, message: "404", data: { kind: "invalid_input", error: { kind: "http", status: 404 } } as never });
        const probe = { input, answer: () => resolve({ hasRanges: true, size: 1 }), fail: () => reject(failure) };
        sent.push(probe);
        out.push(probe);
      }),
  });
  const { form, dispose } = createRoot((dispose) => ({ form: createAddForm(api, inputs.join("\n")), dispose }));
  /** The oldest probe out answers, or fails. */
  const settleOne = async (isFailed = false) => {
    const probe = out.shift();
    if (isFailed) {
      probe?.fail();
    } else {
      probe?.answer();
    }
    await vi.advanceTimersByTimeAsync(0);
  };
  return { form, dispose, sent, out, settleOne };
}

describe("the add dialog's probes", () => {
  it.each([10, 300])("are sent two at a time, the next as one answers, each row once, of %i rows", async (rows) => {
    const { form, sent, out, settleOne } = open(links(rows));
    expect(out).toHaveLength(PROBES_AT_ONCE);

    let most = 0;
    while (out.length > 0) {
      most = Math.max(most, out.length);
      await settleOne();
    }

    expect(most).toBe(PROBES_AT_ONCE);
    expect(sent.map((probe) => probe.input)).toEqual(links(rows));
    expect(form.entries().every((entry) => entry.status.kind === "ready")).toBe(true);
  });

  it("sends a row the person retries before the pasted rows still waiting", async () => {
    const { form, sent, settleOne } = open(links(10));
    await settleOne(true);
    expect(form.row(link(0))?.status.kind).toBe("failed");

    form.retry(link(0));
    await settleOne();

    expect(sent.map((probe) => probe.input)).toEqual([link(0), link(1), link(2), link(0)]);
  });

  it("never sends the probe of a row removed while it waited", async () => {
    const { form, sent, out, settleOne } = open(links(10));
    form.edit(links(3).join("\n"));
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);

    while (out.length > 0) {
      await settleOne();
    }

    expect(sent.map((probe) => probe.input)).toEqual(links(3));
  });

  it("sends nothing more once the dialog closes", async () => {
    const { dispose, sent, settleOne } = open(links(10));

    dispose();
    await settleOne();
    await settleOne();

    expect(sent).toHaveLength(PROBES_AT_ONCE);
  });
});
