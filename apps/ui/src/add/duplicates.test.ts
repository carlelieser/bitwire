import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { type CheckDuplicatesResult, type DuplicateRow, EngineApi, type JobCheckDuplicatesParams } from "../engine/rpc.gen";
import { createAddForm } from "./form";

const LINK = "https://files.example/a.iso";
const OTHER = "https://files.example/b.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

interface Asked {
  params: JobCheckDuplicatesParams;
  answer: (rows: DuplicateRow[]) => void;
  refuse: (error: Error) => void;
}

/** An engine whose `job.checkDuplicates` answers only when the test says so; every other call hangs, so probes stay out. */
function gatedEngine() {
  const asked: Asked[] = [];
  const calls: string[] = [];
  const api = new EngineApi({
    call: (method, params) => {
      calls.push(method);
      if (method !== "job.checkDuplicates") {
        return new Promise(() => undefined);
      }
      return new Promise((resolve, reject) =>
        asked.push({
          params: params as JobCheckDuplicatesParams,
          answer: (duplicates) => resolve({ duplicates } satisfies CheckDuplicatesResult),
          refuse: reject,
        }),
      );
    },
  });
  return { api, asked, calls };
}

const existing = (job: string): DuplicateRow => ({ kind: "existing", job, state: "paused" });
const settle = () => vi.advanceTimersByTimeAsync(0);
const open = (api: EngineApi, text: string) => createRoot(() => createAddForm(api, text));

describe("the duplicate check", () => {
  it("shows the duplicate line when the reply comes, and holds Download for nothing meanwhile", async () => {
    const engine = gatedEngine();
    const form = open(engine.api, LINK);
    await settle();

    expect(engine.asked.map((call) => call.params)).toEqual([{ inputs: [LINK] }]);
    expect(form.row(LINK)?.duplicate).toBeUndefined();
    expect(form.canSubmit()).toBe(true);

    engine.asked[0]?.answer([existing("j1")]);
    await settle();

    expect(form.row(LINK)?.duplicate).toEqual({ of: { id: "j1", state: "paused" }, choice: "skip" });
  });

  it("leaves a fresh link without a line", async () => {
    const engine = gatedEngine();
    const form = open(engine.api, LINK);
    await settle();

    engine.asked[0]?.answer([{ kind: "fresh" }]);
    await settle();

    expect(form.row(LINK)?.duplicate).toBeUndefined();
  });

  it("drops a reply for a row that was edited away, and shows the new row's own answer", async () => {
    const engine = gatedEngine();
    const form = open(engine.api, LINK);
    await settle();

    form.edit(OTHER);
    await vi.advanceTimersByTimeAsync(300);
    expect(engine.asked.map((call) => call.params.inputs)).toEqual([[LINK], [OTHER]]);

    engine.asked[0]?.answer([existing("j1")]);
    await settle();
    expect(form.row(OTHER)?.duplicate).toBeUndefined();

    engine.asked[1]?.answer([existing("j2")]);
    await settle();
    expect(form.row(OTHER)?.duplicate?.of.id).toBe("j2");
  });

  it("asks only about rows it has not asked about", async () => {
    const engine = gatedEngine();
    const form = open(engine.api, LINK);
    await settle();

    form.append(OTHER);
    await settle();

    expect(engine.asked.map((call) => call.params.inputs)).toEqual([[LINK], [OTHER]]);
  });

  it("asks in calls of at most 500 rows", async () => {
    const engine = gatedEngine();
    const links = Array.from({ length: 501 }, (_, index) => `https://files.example/f${index}.iso`);
    open(engine.api, links.join("\n"));
    await settle();
    engine.asked[0]?.answer(links.slice(0, 500).map(() => ({ kind: "fresh" })));
    await settle();

    expect(engine.asked.map((call) => call.params.inputs.length)).toEqual([500, 1]);
  });

  it("asks again without the row the engine refused, as the add would refuse it", async () => {
    const engine = gatedEngine();
    const form = open(engine.api, `ftp-ish:${LINK}\n${LINK}`);
    await settle();
    const refusal = new EngineError({ code: 1104, message: "unsupported", data: { kind: "unsupported_locator", path: "inputs[0]" } as never });

    engine.asked[0]?.refuse(refusal);
    await settle();
    expect(engine.asked[1]?.params.inputs).toEqual([LINK]);
    engine.asked[1]?.answer([existing("j1")]);
    await settle();

    expect(form.row(LINK)?.duplicate?.of.id).toBe("j1");
  });

  it("keeps a failure as a reason, shows no line, and asks again at the next change of the rows", async () => {
    const engine = gatedEngine();
    const form = open(engine.api, LINK);
    await settle();

    engine.asked[0]?.refuse(new EngineError({ code: -32603, message: "check broke", data: { kind: "internal" } }));
    await settle();

    expect(form.duplicatesFailure()).toBe("check broke");
    expect(form.row(LINK)?.duplicate).toBeUndefined();

    form.append(OTHER);
    await settle();
    expect(engine.asked.map((call) => call.params.inputs)).toEqual([[LINK], [LINK, OTHER]]);
  });
});
