import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi } from "../engine/rpc.gen";
import { type Call, fakeApi, type Intercept } from "../request/fakeApi";
import { createAddForm } from "./form";

const LINK = "https://files.example/a.iso";
const WALLED = "https://files.example/needs-cookie.iso";
const SECRET = "session=s3cr3t-value";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

async function open(inputs: string[], intercept?: Intercept) {
  const { api, calls } = await fakeApi("request-options", intercept);
  const form = createRoot(() => createAddForm(api, inputs.join("\n"), () => undefined));
  await vi.advanceTimersByTimeAsync(0);
  return { form, calls, api };
}

const methods = (calls: Call[], method: string) => calls.filter(([name]) => name === method).map(([, params]) => params);

describe("options sent with the probe", () => {
  it("probes again with the options once typing settles, and not before", async () => {
    const { form, calls } = await open([WALLED]);
    expect(form.selected()?.status.kind).toBe("failed");

    form.changeRequest(WALLED, { cookies: { kind: "set", value: SECRET } });
    await vi.advanceTimersByTimeAsync(299);
    expect(methods(calls, "job.probe")).toHaveLength(1);

    await vi.advanceTimersByTimeAsync(1);
    expect(methods(calls, "job.probe").at(-1)).toEqual({ input: WALLED, options: { cookies: SECRET } });
    expect(form.selected()?.status.kind).toBe("ready");
  });

  it("checks a row again when its probe succeeds after failing, but not one the person unchecked", async () => {
    const { form } = await open([WALLED]);
    expect(form.selected()?.isChecked).toBe(false);

    form.changeRequest(WALLED, { cookies: { kind: "set", value: SECRET } });
    await vi.advanceTimersByTimeAsync(300);
    expect(form.selected()?.isChecked).toBe(true);

    form.toggle(WALLED);
    form.probe(WALLED);
    await vi.advanceTimersByTimeAsync(0);
    expect(form.selected()?.isChecked).toBe(false);
  });

  it("probes once for a burst of edits", async () => {
    const { form, calls } = await open([LINK]);

    form.changeRequest(LINK, { userAgent: "A" });
    await vi.advanceTimersByTimeAsync(200);
    form.changeRequest(LINK, { userAgent: "Ag" });
    await vi.advanceTimersByTimeAsync(300);

    expect(methods(calls, "job.probe")).toEqual([{ input: LINK }, { input: LINK, options: { userAgent: "Ag" } }]);
  });

  it("does not probe again for the connection count, which only the job takes", async () => {
    const { form, calls } = await open([LINK]);

    form.changeRequest(LINK, { connections: "4" });
    await vi.advanceTimersByTimeAsync(1_000);

    expect(methods(calls, "job.probe")).toHaveLength(1);
  });

  it("ignores the answer to a probe that a later one has replaced", async () => {
    const answers: ((result: { hasRanges: boolean; size: number }) => void)[] = [];
    const api = new EngineApi({ call: () => new Promise((resolve) => answers.push(resolve as never)) });
    const form = createRoot(() => createAddForm(api, LINK, () => undefined));

    form.probe(LINK);
    answers[1]?.({ hasRanges: true, size: 2 });
    answers[0]?.({ hasRanges: true, size: 1 });
    await vi.advanceTimersByTimeAsync(0);

    expect(form.selected()?.status).toMatchObject({ kind: "ready", probe: { size: 2 } });
  });
});

describe("a refused option", () => {
  it("shows under its field, keeps the row checked, and blocks Download until the field is edited", async () => {
    const { form } = await open([LINK]);

    form.changeRequest(LINK, { headers: { kind: "set", value: [{ name: "Host", value: "x" }] } });
    await vi.advanceTimersByTimeAsync(300);

    expect(form.selected()).toMatchObject({ isChecked: true, status: { kind: "refused" }, refusals: { headers: "the Host header is set by Bitwire" } });
    expect(form.canSubmit()).toBe(false);

    form.edited(LINK, "headers");
    form.changeRequest(LINK, { headers: { kind: "set", value: [{ name: "X-Token", value: "t" }] } });
    expect(form.selected()?.refusals).toEqual({});
    await vi.advanceTimersByTimeAsync(300);
    expect(form.selected()?.status.kind).toBe("ready");
    expect(form.canSubmit()).toBe(true);
  });

  it.each([
    ["cookies", { cookies: { kind: "set" as const, value: "bad\u00e9=1" } }],
    ["userAgent", { userAgent: "agent\u0001" }],
    ["referrer", { referrer: "ftp://files.example/" }],
  ] as const)("lands under %s", async (field, change) => {
    const { form } = await open([LINK]);

    form.changeRequest(LINK, change);
    await vi.advanceTimersByTimeAsync(300);

    expect(Object.keys(form.selected()?.refusals ?? {})).toEqual([field]);
  });

  it("blocks Download for a connection count outside 1 to 32 without asking the engine", async () => {
    const { form, calls } = await open([LINK]);

    form.changeRequest(LINK, { connections: "33" });

    expect(form.canSubmit()).toBe(false);
    expect(methods(calls, "job.add")).toEqual([]);
  });
});

describe("adding with options", () => {
  it("sends the options and the connection count with job.add", async () => {
    const { form, calls } = await open([LINK]);
    form.changeRequest(LINK, {
      headers: { kind: "set", value: [{ name: "X-Token", value: "t" }] },
      cookies: { kind: "set", value: SECRET },
      userAgent: "Agent/1",
      referrer: "https://files.example/page",
      connections: "6",
    });
    await vi.advanceTimersByTimeAsync(300);

    await form.send(false, async () => undefined);

    expect(methods(calls, "job.add")).toEqual([
      {
        inputs: [LINK],
        options: { headers: [{ name: "X-Token", value: "t" }], cookies: SECRET, userAgent: "Agent/1", referrer: "https://files.example/page", maxConnections: 6 },
        onDuplicate: "skip",
      },
    ]);
  });

  it("adds rows with different options in calls of their own and rows with the same options together", async () => {
    const other = "https://files.example/b.iso";
    const third = "https://files.example/c.iso";
    const { form, calls } = await open([LINK, other, third]);
    form.changeRequest(LINK, { userAgent: "One" });
    form.changeRequest(third, { userAgent: "One" });
    await vi.advanceTimersByTimeAsync(300);

    await form.send(false, async () => undefined);

    expect(methods(calls, "job.add")).toEqual([
      { inputs: [LINK, third], options: { userAgent: "One" }, onDuplicate: "skip" },
      { inputs: [other], options: {}, onDuplicate: "skip" },
    ]);
  });

  it("keeps no typed value once the jobs are added", async () => {
    const { form } = await open([LINK]);
    form.changeRequest(LINK, { cookies: { kind: "set", value: SECRET }, headers: { kind: "set", value: [{ name: "X-Token", value: "t0k3n" }] } });
    await vi.advanceTimersByTimeAsync(300);

    await form.send(false, async () => undefined);

    expect(JSON.stringify(form.entries())).not.toContain("s3cr3t");
    expect(JSON.stringify(form.entries())).not.toContain("t0k3n");
  });

  it("puts a refusal at add time under its field and leaves rows already added out of the list", async () => {
    const other = "https://files.example/b.iso";
    const refuse: Intercept = (method, params) => (method === "job.add" && JSON.stringify(params).includes("Agent") ? new EngineError({ code: 1104, message: "the user agent must not be empty", data: { kind: "invalid_input", field: "userAgent" } }) : undefined);
    const { form } = await open([LINK, other], refuse);
    form.changeRequest(other, { userAgent: "Agent" });

    await form.send(false, async () => undefined);

    expect(form.failure()).toBeNull();
    expect(form.entries().map((entry) => [entry.input, entry.refusals])).toEqual([[other, { userAgent: "the user agent must not be empty" }]]);
  });

  it("shows a failure that names no field as the dialog's alert", async () => {
    const refuse: Intercept = (method) => (method === "job.add" ? new EngineError({ code: -32603, message: "the credential store is unavailable", data: { kind: "internal" } }) : undefined);
    const { form } = await open([LINK], refuse);
    form.changeRequest(LINK, { cookies: { kind: "set", value: SECRET } });

    await form.send(false, async () => undefined);

    expect(form.failure()).toBe("the credential store is unavailable");
    expect(form.selected()?.refusals).toEqual({});
  });
});
