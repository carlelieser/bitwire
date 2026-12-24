import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi } from "../engine/rpc.gen";
import { type Call, fakeApi, type Intercept } from "../request/fakeApi";
import { createAddForm } from "./form";
import { checking } from "./model";
import { submit } from "./submit";

const LINK = "https://files.example/a.iso";
const WALLED = "https://files.example/needs-cookie.iso";
const SECRET = "session=s3cr3t-value";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

async function open(inputs: string[], intercept?: Intercept) {
  const { api, calls } = await fakeApi("request-options", intercept);
  const form = createRoot(() => createAddForm(api, inputs.join("\n"), { findJob: () => undefined }));
  await vi.advanceTimersByTimeAsync(0);
  return { form, calls, api };
}

/** The engine refusing `method` as it does an option, with `data.field` and `data.path` and no value. */
function refusing(method: string, data: { field: string; path: string }): Intercept {
  return (called) => (called === method ? new EngineError({ code: 1104, message: "the engine's own words", data: { kind: "invalid_input", ...data } as never }) : undefined);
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
    const form = createRoot(() => createAddForm(api, LINK, { findJob: () => undefined }));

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

    expect(form.selected()).toMatchObject({ isChecked: true, status: { kind: "refused" }, refusals: { headers: { text: expect.stringContaining("Header 1's name can't be used"), header: { row: 0, part: "name" } } } });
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

  it("words a probe's refusal of cookies as the cookies', not as options shared by several links", async () => {
    const { form } = await open([LINK]);

    form.changeRequest(LINK, { cookies: { kind: "set", value: "bad\u00e9=1" } });
    await vi.advanceTimersByTimeAsync(300);

    expect(form.selected()?.refusals.cookies?.text).toBe("These cookies can't be used: they must be printable ASCII, at most 8 KiB.");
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
        inputs: [{ input: LINK, options: { headers: [{ name: "X-Token", value: "t" }], cookies: SECRET, userAgent: "Agent/1", referrer: "https://files.example/page", maxConnections: 6 } }],
        options: {},
        onDuplicate: "skip",
      },
    ]);
  });

  it("adds every row in one call, each with its own options, for rows of different sites too", async () => {
    const other = "https://cdn.example/b.iso";
    const third = "https://files.example/c.iso";
    const { form, calls } = await open([LINK, other, third]);
    form.changeRequest(LINK, { cookies: { kind: "set", value: "a=1" } });
    form.changeRequest(other, { cookies: { kind: "set", value: "b=2" }, userAgent: "Two" });
    await vi.advanceTimersByTimeAsync(300);

    await form.send(false, async () => undefined);

    expect(methods(calls, "job.add")).toEqual([
      {
        inputs: [{ input: LINK, options: { cookies: "a=1" } }, { input: other, options: { cookies: "b=2", userAgent: "Two" } }, third],
        options: {},
        onDuplicate: "skip",
      },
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

  it("puts a refusal at add time under the field of the row its path names, and no other row", async () => {
    const other = "https://files.example/b.iso";
    const refuse = refusing("job.add", { field: "userAgent", path: "inputs[1].options.userAgent" });
    const { form } = await open([LINK, other], refuse);
    form.changeRequest(LINK, { userAgent: "Fine" });
    form.changeRequest(other, { userAgent: "Agent" });

    await form.send(false, async () => undefined);

    expect(form.failure()).toBeNull();
    expect(form.entries().map((entry) => [entry.input, Object.keys(entry.refusals), entry.status.kind === "refused"])).toEqual([
      [LINK, [], false],
      [other, ["userAgent"], true],
    ]);
  });

  it("counts a header path among the rows sent, so an empty row above it does not shift it", async () => {
    const refuse = refusing("job.add", { field: "headers", path: "inputs[0].options.headers[1].value" });
    const { form } = await open([LINK], refuse);
    const rows = [{ name: "A", value: "1" }, { name: "", value: "" }, { name: "B", value: "2" }];
    form.changeRequest(LINK, { headers: { kind: "set", value: rows } });

    await form.send(false, async () => undefined);

    expect(form.selected()?.refusals.headers).toEqual({ text: "Header 3's value can't be used: it must be printable ASCII, at most 8 KiB.", header: { row: 2, part: "value" } });
  });

  it("lets a row refused at add time go ahead once the field is edited", async () => {
    const refuse = refusing("job.add", { field: "maxConnections", path: "inputs[0].options.maxConnections" });
    const { form } = await open([LINK], refuse);
    form.changeRequest(LINK, { connections: "6" });
    await form.send(false, async () => undefined);
    expect(form.canSubmit()).toBe(false);

    form.changeRequest(LINK, { connections: "7" });
    form.edited(LINK, "maxConnections");
    await vi.advanceTimersByTimeAsync(300);

    expect(form.selected()?.status.kind).toBe("ready");
    expect(form.canSubmit()).toBe(true);
  });

  it("shows a refusal of options shared by the call in the alert, since no row owns it", async () => {
    const refuse = refusing("job.add", { field: "cookies", path: "options.cookies" });
    const { form } = await open([LINK], refuse);
    form.changeRequest(LINK, { cookies: { kind: "set", value: SECRET } });

    await form.send(false, async () => undefined);

    expect(form.failure()).toBe("The cookies set for all of these links would reach more than one site. Give each link its own.");
    expect(form.selected()?.refusals).toEqual({});
  });

  it("words a keychain failure from its detail, not from the engine's message", async () => {
    const refuse: Intercept = (method) =>
      method === "job.add" ? new EngineError({ code: 1301, message: "the credential store could not be reached: locked", data: { kind: "storage", error: { kind: "storage", detail: "credentials_unavailable" } } }) : undefined;
    const { form } = await open([LINK], refuse);
    form.changeRequest(LINK, { cookies: { kind: "set", value: SECRET } });

    await form.send(false, async () => undefined);

    expect(form.failure()).toBe("Bitwire couldn't reach the system keychain to keep the cookies and headers. Unlock it, then try again.");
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

describe("rows whose options no job took", () => {
  it("names the rows the engine lists by their place in the call", async () => {
    const other = "https://files.example/b.iso";
    const api = new EngineApi({ call: () => Promise.resolve({ jobs: [], requestOptionsNotApplied: [1] }) });
    const entries = [LINK, other].map((input) => ({ ...checking(input), status: { kind: "ready" as const, probe: { hasRanges: true } } }));

    const added = await submit(api, { entries, folder: "", isPaused: false });

    expect(added.notApplied.map((entry) => entry.input)).toEqual([other]);
  });
});
