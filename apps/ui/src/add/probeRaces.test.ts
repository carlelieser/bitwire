import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi, type ProbeResult } from "../engine/rpc.gen";
import { createAddForm } from "./form";

const LINK = "https://files.example/a.iso";
const OTHER = "https://files.example/b.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

interface Asked {
  method: string;
  params: unknown;
  answer: (result: unknown) => void;
  refuse: (error: Error) => void;
}

/** An engine that answers each call only when the test says so. */
function stubEngine() {
  const asked: Asked[] = [];
  const api = new EngineApi({
    call: (method, params) => new Promise((answer, refuse) => asked.push({ method, params, answer, refuse })),
  });
  const probes = () => asked.filter((call) => call.method === "job.probe");
  return { api, asked, probes };
}

const found = (size: number): ProbeResult => ({ hasRanges: true, size });
const refusal = (field: string, path: string) => new EngineError({ code: 1104, message: "refused", data: { kind: "invalid_input", field, path } as never });

async function open(inputs: string[]) {
  const engine = stubEngine();
  const form = createRoot(() => createAddForm(engine.api, inputs.join("\n"), { findJob: () => undefined }));
  engine.probes().forEach((call) => call.answer(found(1)));
  await vi.advanceTimersByTimeAsync(0);
  return { ...engine, form };
}

/** Download pressed: the call is made, and the engine says no about `field` of row 0. */
async function pressDownload(session: Awaited<ReturnType<typeof open>>, field: string) {
  const sending = session.form.send(false, async () => undefined);
  await vi.advanceTimersByTimeAsync(0);
  const add = session.asked.find((call) => call.method === "job.add");
  add?.refuse(refusal(field, `inputs[0].options.${field}`));
  await sending;
}

describe("a probe the person's edit has left behind", () => {
  it("is not made for a row that was removed before it fired", async () => {
    const { form, probes } = await open([LINK, OTHER]);
    form.edit(LINK);
    await vi.advanceTimersByTimeAsync(100);
    form.changeRequest(OTHER, { userAgent: "Agent" });
    await vi.advanceTimersByTimeAsync(200);
    expect(form.entries().map((entry) => entry.input)).toEqual([LINK]);

    await vi.advanceTimersByTimeAsync(300);

    expect(probes()).toHaveLength(2);
  });

  it("is not made for a row that was removed and then added again, which probed once on its own", async () => {
    const { form, probes } = await open([LINK, OTHER]);
    form.edit(LINK);
    await vi.advanceTimersByTimeAsync(100);
    form.changeRequest(OTHER, { userAgent: "Agent" });
    await vi.advanceTimersByTimeAsync(200);
    form.append(OTHER);
    expect(probes()).toHaveLength(3);

    await vi.advanceTimersByTimeAsync(1_000);

    expect(probes()).toHaveLength(3);
  });
});

describe("an option the probe does not carry", () => {
  it("lets a row refused for its connections go ahead when edited, without contacting the site again", async () => {
    const session = await open([LINK]);
    session.form.changeRequest(LINK, { connections: "40" });
    session.form.changeRequest(LINK, { connections: "6" });
    await pressDownload(session, "maxConnections");
    expect(session.form.canSubmit()).toBe(false);

    session.form.changeRequest(LINK, { connections: "7" });
    session.form.edited(LINK, "maxConnections");
    await vi.advanceTimersByTimeAsync(1_000);

    expect(session.probes()).toHaveLength(1);
    expect(session.form.selected()?.status).toMatchObject({ kind: "ready", probe: { size: 1 } });
    expect(session.form.canSubmit()).toBe(true);
  });

  it("does the same for the speed limit", async () => {
    const session = await open([LINK]);
    await pressDownload(session, "downloadLimit");

    session.form.changeRequest(LINK, { downloadLimit: { isOn: true, amount: "1", unit: "MB" } });
    session.form.edited(LINK, "downloadLimit");
    await vi.advanceTimersByTimeAsync(1_000);

    expect(session.probes()).toHaveLength(1);
    expect(session.form.selected()?.status.kind).toBe("ready");
  });

  it("still probes again for an option the probe carries", async () => {
    const session = await open([LINK]);
    await pressDownload(session, "userAgent");

    session.form.changeRequest(LINK, { userAgent: "Agent" });
    session.form.edited(LINK, "userAgent");
    await vi.advanceTimersByTimeAsync(300);

    expect(session.probes()).toHaveLength(2);
  });
});

describe("a refusal from job.add", () => {
  it("is not cleared by the answer of a probe that was in flight when Download was pressed", async () => {
    const session = await open([LINK]);
    session.form.changeRequest(LINK, { userAgent: "Agent" });
    await vi.advanceTimersByTimeAsync(300);
    expect(session.form.selected()?.status.kind).toBe("checking");

    await pressDownload(session, "maxConnections");
    session.probes()[1]?.answer(found(2));
    await vi.advanceTimersByTimeAsync(0);

    expect(session.form.selected()).toMatchObject({ status: { kind: "refused" }, refusals: { maxConnections: expect.anything() } });
    expect(session.form.canSubmit()).toBe(false);
  });

  it("is not cleared by an older probe that answers after a refusal of its own", async () => {
    const session = await open([LINK]);
    session.form.changeRequest(LINK, { userAgent: "Agent" });
    await vi.advanceTimersByTimeAsync(300);
    await pressDownload(session, "maxConnections");

    session.probes()[1]?.refuse(refusal("userAgent", "userAgent"));
    await vi.advanceTimersByTimeAsync(0);

    expect(Object.keys(session.form.selected()?.refusals ?? {})).toEqual(["maxConnections"]);
  });

  it("is not cleared by a probe that was still waiting out its pause when Download was pressed", async () => {
    const session = await open([LINK]);
    session.form.changeRequest(LINK, { userAgent: "Agent" });
    await vi.advanceTimersByTimeAsync(100);

    await pressDownload(session, "maxConnections");
    await vi.advanceTimersByTimeAsync(1_000);

    expect(session.probes()).toHaveLength(1);
    expect(session.form.selected()?.status.kind).toBe("refused");
  });
});

describe("a refusal from job.add that is cleared again", () => {
  it("probes the row again when an edit the probe carries was still waiting, rather than restoring the older answer", async () => {
    const session = await open([LINK]);
    session.form.changeRequest(LINK, { userAgent: "Agent" });
    await vi.advanceTimersByTimeAsync(100);
    await pressDownload(session, "maxConnections");

    session.form.edited(LINK, "maxConnections");
    await vi.advanceTimersByTimeAsync(300);
    session.probes()[1]?.answer(found(2));
    await vi.advanceTimersByTimeAsync(0);

    expect(session.probes()).toHaveLength(2);
    expect(session.form.selected()?.status).toMatchObject({ kind: "ready", probe: { size: 2 } });
  });

  it("probes a row refused before its first probe finished", async () => {
    const engine = stubEngine();
    const form = createRoot(() => createAddForm(engine.api, LINK, { findJob: () => undefined }));
    const session = { ...engine, form };
    await pressDownload(session, "maxConnections");
    expect(form.selected()?.status.kind).toBe("refused");

    form.edited(LINK, "maxConnections");
    await vi.advanceTimersByTimeAsync(300);
    engine.probes()[1]?.answer(found(3));
    await vi.advanceTimersByTimeAsync(0);

    expect(engine.probes()).toHaveLength(2);
    expect(form.selected()?.status).toMatchObject({ kind: "ready", probe: { size: 3 } });
  });
});
