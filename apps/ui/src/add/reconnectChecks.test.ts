// The add dialog's checks across a reconnect (P-147): each row's probe and the
// duplicate check run again for the rows as they are, the rows show their
// checking state until the new connection answers, and an answer of the old
// connection is dropped. Order is decided by the test's answers.

import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi, type ProbeResult } from "../engine/rpc.gen";
import { closedOn, existing, fresh, talkingTransport } from "../testing/duplicateEngine";
import { ManualScheduler } from "../testing/manualScheduler";
import { createAddForm } from "./form";

const LINK = "https://files.example/a.iso";
const OTHER = "https://files.example/b.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

interface Asked {
  method: string;
  answer: (result: unknown) => void;
  refuse: (error: Error) => void;
}

const found = (size: number): ProbeResult => ({ hasRanges: true, size });
const settle = () => vi.advanceTimersByTimeAsync(0);

/** The dialog's form over an engine that answers each call only when the test says so, on connection 1 until it reconnects. */
async function open(inputs: string[]) {
  const asked: Asked[] = [];
  const api = new EngineApi({ call: (method) => new Promise((answer, refuse) => asked.push({ method, answer, refuse })) });
  const heard = talkingTransport();
  const form = createRoot(() => createAddForm(api, inputs.join("\n"), { scheduler: new ManualScheduler(), transport: heard.transport }));
  const of = (method: string) => asked.filter((call) => call.method === method);
  await settle();
  return { form, heard, probes: () => of("job.probe"), checks: () => of("job.checkDuplicates") };
}

type Opened = Awaited<ReturnType<typeof open>>;

/** The engine answers every row's probe, and the duplicate check with `rows`. */
async function answered(opened: Opened, rows = [fresh]) {
  opened.probes().forEach((call, index) => call.answer(found(index + 1)));
  opened.checks().forEach((call) => call.answer({ duplicates: rows }));
  await settle();
}

const statuses = (opened: Opened) => opened.form.entries().map((entry) => entry.status.kind);

describe("the add dialog's rows across a reconnect", () => {
  it("are probed again once the engine is back, each checking until its answer comes", async () => {
    const opened = await open([LINK, OTHER]);
    await answered(opened);
    expect(statuses(opened)).toEqual(["ready", "ready"]);

    opened.heard.reconnect();
    await settle();

    expect(statuses(opened)).toEqual(["checking", "checking"]);
    expect(opened.probes()).toHaveLength(4);
    opened.probes()[2]?.answer(found(30));
    opened.probes()[3]?.answer(found(40));
    await settle();
    expect(opened.form.entries().map((entry) => (entry.status.kind === "ready" ? entry.status.probe.size : undefined))).toEqual([30, 40]);
  });

  it("keep the text and the options the person chose", async () => {
    const opened = await open([LINK]);
    await answered(opened);
    opened.form.setName(LINK, "mine.iso");
    opened.form.changeRequest(LINK, { userAgent: "Agent" });
    await vi.advanceTimersByTimeAsync(300);
    opened.probes().at(-1)?.answer(found(2));
    await settle();

    opened.heard.reconnect();
    await settle();

    expect(opened.form.text()).toBe(LINK);
    expect(opened.form.row(LINK)?.name).toBe("mine.iso");
    expect(opened.form.row(LINK)?.request.userAgent).toBe("Agent");
  });

  it("drop the old connection's probe failure that comes after the engine is back", async () => {
    const opened = await open([LINK]);
    opened.checks().forEach((call) => call.answer({ duplicates: [fresh] }));

    opened.heard.reconnect();
    await settle();
    opened.probes()[0]?.refuse(closedOn(1, true));
    await settle();

    expect(statuses(opened)).toEqual(["checking"]);
    opened.probes()[1]?.answer(found(7));
    await settle();
    expect(statuses(opened)).toEqual(["ready"]);
  });
});

describe("the duplicate check across a reconnect", () => {
  it("asks again about a row it had answered, and takes back a mark the engine no longer gives", async () => {
    const opened = await open([LINK]);
    await answered(opened, [existing("j1")]);
    expect(opened.form.row(LINK)?.duplicate?.of.id).toBe("j1");

    opened.heard.reconnect();
    await settle();

    expect(opened.checks()).toHaveLength(2);
    opened.checks()[1]?.answer({ duplicates: [fresh] });
    await settle();
    expect(opened.form.row(LINK)?.duplicate).toBeUndefined();
  });

  it("marks a row whose download the engine made before the connection dropped", async () => {
    const opened = await open([LINK]);
    await answered(opened, [fresh]);

    opened.heard.reconnect();
    await settle();
    opened.checks()[1]?.answer({ duplicates: [existing("j2")] });
    await settle();

    expect(opened.form.row(LINK)?.duplicate?.of.id).toBe("j2");
  });
});
