import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { fakeApi, type Intercept } from "../request/fakeApi";
import { blankSignIn } from "../request/signIn";
import { createAddForm } from "./form";

const FIRST = "https://files.example/a.iso";
const SECOND = "https://files.example/b.iso";
const SECRET = "pa55-s3cret-w0rd";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

function refusing(path: string): Intercept {
  const data = { kind: "invalid_input", field: "credentials", path } as never;
  return (method) => (method === "job.add" ? new EngineError({ code: 1104, message: "the engine's own words about a login", data }) : undefined);
}

async function open(intercept: Intercept) {
  const { api } = await fakeApi("request-options", intercept);
  const form = createRoot(() => createAddForm(api, `${FIRST}\n${SECOND}`, { findJob: () => undefined }));
  await vi.advanceTimersByTimeAsync(0);
  form.changeRequest(FIRST, { signIn: { kind: "set", value: { ...blankSignIn(), userName: "ann", password: SECRET } } });
  return form;
}

describe("a sign-in refused at add time", () => {
  it("puts one refused at a row's own value under that row's sign-in, in the window's words", async () => {
    const form = await open(refusing("inputs[1].options.credentials.password"));

    await form.send(false, async () => undefined);

    expect(form.entries().map((entry) => Object.keys(entry.refusals))).toEqual([[], ["credentials"]]);
    expect(form.entries()[1]?.refusals.credentials).toEqual({ text: "This password can't be used: it can't hold a control character or be over 8 KiB.", signIn: "password" });
    expect(form.failure()).toBeNull();
  });

  it("puts a login the link holds, refused at the link, under that row's sign-in", async () => {
    const form = await open(refusing("inputs[0].input"));

    await form.send(false, async () => undefined);

    expect(form.entries()[0]?.refusals.credentials?.signIn).toBe("link");
    expect(form.entries()[0]?.status.kind).toBe("refused");
    expect(form.canSubmit()).toBe(false);
  });

  it("shows a sign-in shared by the call, which the dialog never sends, in the alert and under no row", async () => {
    const form = await open(refusing("options.credentials"));

    await form.send(false, async () => undefined);

    expect(form.failure()).toBe("The sign-in set for all of these links would reach more than one site. Give each link its own.");
    expect(form.entries().flatMap((entry) => Object.keys(entry.refusals))).toEqual([]);
  });

  it("lets the row go ahead once its sign-in is edited, as the probe found it", async () => {
    const form = await open(refusing("inputs[0].options.credentials.userName"));
    await form.send(false, async () => undefined);
    expect(form.canSubmit()).toBe(false);

    form.changeRequest(FIRST, { signIn: { kind: "set", value: { ...blankSignIn(), userName: "bob", password: SECRET } } });
    form.edited(FIRST, "credentials");
    await vi.advanceTimersByTimeAsync(300);

    expect(form.entries()[0]?.refusals).toEqual({});
    expect(form.canSubmit()).toBe(true);
  });

  it("forgets the typed secret once the jobs are added", async () => {
    const form = await open(() => undefined);

    await form.send(false, async () => undefined);

    expect(JSON.stringify(form.entries())).not.toContain(SECRET);
  });
});
