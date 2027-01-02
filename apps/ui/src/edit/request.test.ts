import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { type Call, fakeApi, type Intercept } from "../request/fakeApi";
import { EVERYTHING_SAVED, NO_OPTIONS, ONLY_HEADERS } from "../preview/requestJobs";
import type { RequestDraft } from "../request/model";
import { createEditForm } from "./form";

async function open(name: string, intercept?: Intercept) {
  const { api, calls } = await fakeApi("request-options", intercept);
  const job = (await api.jobList()).jobs.find((entry) => entry.name === name) as JobView;
  const saved: unknown[] = [];
  const form = createRoot(() => createEditForm(api, () => [job], () => saved.push(true)));
  await Promise.resolve();
  await Promise.resolve();
  return { form, calls, api, job, saved };
}

const updates = (calls: Call[]) => calls.filter(([method]) => method === "job.update").map(([, params]) => params);

describe("what the editor reads", () => {
  it("asks for the request view, and keeps names and counts of what is saved", async () => {
    const { form, calls, job } = await open(EVERYTHING_SAVED);

    expect(calls.find(([method]) => method === "job.get")?.[1]).toEqual({ id: job.id, include: ["request"] });
    expect(form.request.isLoaded()).toBe(true);
    expect(form.request.saved()).toEqual({ headerNames: ["Authorization", "X-Api-Key"], cookieNames: ["session", "theme"], cookieCount: 2, userAgent: "Mozilla/5.0 (preview)", referrer: "https://example.com", maxConnections: 6, downloadLimit: 2_500_000 });
    expect(form.request.draft().headers).toEqual({ kind: "keep" });
    expect(form.canSave()).toBe(false);
  });

  it("starts with empty fields for a job that has no options", async () => {
    const { form } = await open(NO_OPTIONS);

    expect(form.request.draft().headers).toEqual({ kind: "set", value: [] });
    expect(form.request.draft().cookies).toEqual({ kind: "set", value: "" });
  });

  it("says why when the saved options could not be read", async () => {
    const failing: Intercept = (method, params) => (method === "job.get" && JSON.stringify(params).includes("request") ? new EngineError({ code: -32603, message: "the saved options cannot be opened", data: { kind: "internal" } }) : undefined);
    const { form } = await open(EVERYTHING_SAVED, failing);

    expect(form.request.isLoaded()).toBe(false);
    expect(form.request.failure()).toBe("the saved options cannot be opened");
  });

  it("says saved cookies are unreadable and clears all secrets when only a cookie is entered", async () => {
    const failing: Intercept = (method, params) =>
      method === "job.get" && JSON.stringify(params).includes("request")
        ? new EngineError({ code: -32603, message: "the saved options cannot be opened", data: { kind: "storage", error: { kind: "storage", detail: "credentials_unreadable" } } })
        : undefined;
    const { form, calls, job } = await open(EVERYTHING_SAVED, failing);

    expect(form.request.isLoaded()).toBe(false);
    expect(form.request.isUnreadable()).toBe(true);
    expect(form.request.failure()).toBe("saved cookies unreadable");
    form.request.change({ cookies: { kind: "set", value: "session=new" } });
    await form.submit();

    expect(updates(calls)).toEqual([{ id: job.id, headers: [], cookies: "session=new", credentials: null }]);
  });
});

describe("saving", () => {
  it("replaces saved headers and cookies with what was typed", async () => {
    const { form, calls, job } = await open(EVERYTHING_SAVED);
    form.request.change({ headers: { kind: "set", value: [{ name: "X-Token", value: "t" }] }, cookies: { kind: "set", value: "b=2" } });

    await form.submit();

    expect(updates(calls)).toEqual([{ id: job.id, headers: [{ name: "X-Token", value: "t" }], cookies: "b=2" }]);
  });

  it("removes saved headers and cookies, which is not the same as replacing them", async () => {
    const { form, calls, api, job } = await open(EVERYTHING_SAVED);
    form.request.change({ headers: { kind: "clear" }, cookies: { kind: "clear" } });

    await form.submit();

    expect(updates(calls)).toEqual([{ id: job.id, headers: [], cookies: null }]);
    expect((await api.jobGet({ id: job.id, include: ["request"] })).request).toEqual({ userAgent: "Mozilla/5.0 (preview)", referrerOrigin: "https://example.com" });
  });

  it("returns a removed user agent and referrer to the defaults, and the connection count to the setting", async () => {
    const { form, calls, job } = await open(EVERYTHING_SAVED);
    form.request.change({ userAgent: "", referrer: "", connections: "" });

    await form.submit();

    expect(updates(calls)).toEqual([{ id: job.id, userAgent: null, referrer: null, maxConnections: null }]);
  });

  it("sends what is typed beside the name and the folder in one call", async () => {
    const { form, calls, job } = await open(ONLY_HEADERS);
    form.set("name", "new.iso");
    form.request.change({ userAgent: "Agent/2" });

    await form.submit();

    expect(updates(calls)).toEqual([{ id: job.id, name: "new.iso", userAgent: "Agent/2" }]);
  });

  it("holds the form's secrets only until Save: nothing typed stays in the form", async () => {
    const { form, saved } = await open(ONLY_HEADERS);
    form.request.change({ cookies: { kind: "set", value: "session=s3cr3t" }, headers: { kind: "set", value: [{ name: "X-Token", value: "t0k3n" }] } });

    await form.submit();

    expect(saved).toHaveLength(1);
    expect(JSON.stringify([form.request.draft(), form.request.saved()])).not.toMatch(/s3cr3t|t0k3n/);
  });

  it("does not report a typed value back as saved", async () => {
    const { form, api, job } = await open(NO_OPTIONS);
    form.request.change({ cookies: { kind: "set", value: "session=s3cr3t" } });
    await form.submit();

    const view = await api.jobGet({ id: job.id, include: ["request"] });

    expect(view.request).toEqual({ cookies: { count: 1, names: ["session"] } });
    expect(JSON.stringify(view)).not.toContain("s3cr3t");
  });
});

describe("a refused save", () => {
  it.each([
    ["headers", { headers: { kind: "set" as const, value: [{ name: "Cookie", value: "a=1" }] } }, { header: { row: 0, part: "name" } }, "Header 1's name can't be used."],
    ["referrer", { referrer: "mailto:a@b.example" }, {}, "This referrer can't be used: it must be an http or https address"],
    ["userAgent", { userAgent: "bad\u0007" }, {}, "This user agent can't be used: it must be printable ASCII"],
  ] satisfies [string, Partial<RequestDraft>, object, string][])("words a refused %s from the engine's field and path, under that field, and disables Save until an edit", async (field, change, place, start) => {
    const { form } = await open(NO_OPTIONS);
    form.request.change(change);

    await form.submit();

    expect(form.refused()).toMatchObject({ field, text: expect.stringContaining(start), ...place });
    expect(form.refused()?.text).not.toMatch(/set with the|printable ASCII characters|must be an http or https URL/);
    expect(form.canSave()).toBe(false);
    form.request.change({ referrer: "" });
    expect(form.refused()).toBeUndefined();
  });

  it("changes nothing when one of several changes is refused", async () => {
    const { form, api, job } = await open(NO_OPTIONS);
    form.request.change({ userAgent: "Agent/2", headers: { kind: "set", value: [{ name: "Host", value: "x" }] } });

    await form.submit();

    expect((await api.jobGet({ id: job.id, include: ["request"] })).request).toEqual({});
  });

  it("shows a refused connection count under Connections", async () => {
    const { form } = await open(NO_OPTIONS);
    form.request.change({ connections: "99" });

    expect(form.canSave()).toBe(false);
    expect(form.request.problem()).toBe("Enter a whole number from 1 to 32.");
  });

  it("words a keychain failure from its detail, never from the engine's message", async () => {
    const failing: Intercept = (method) =>
      method === "job.update" ? new EngineError({ code: 1301, message: "the credential store could not be reached: locked", data: { kind: "storage", error: { kind: "storage", detail: "credentials_unavailable" } } }) : undefined;
    const { form } = await open(NO_OPTIONS, failing);
    form.request.change({ cookies: { kind: "set", value: "a=1" } });

    await form.submit();

    expect(form.refused()).toEqual({ field: "sheet", text: "Couldn't save the changes: keychain unavailable." });
  });

  it("words a keychain failure the same when a name changed too, not as a failed move", async () => {
    const failing: Intercept = (method) =>
      method === "job.update" ? new EngineError({ code: 1301, message: "locked", data: { kind: "storage", error: { kind: "storage", detail: "credentials_unreadable" } } }) : undefined;
    const { form } = await open(NO_OPTIONS, failing);
    form.set("name", "other.iso");
    form.request.change({ cookies: { kind: "set", value: "a=1" } });

    await form.submit();

    expect(form.refused()).toEqual({ field: "sheet", text: "Couldn't save the changes: saved cookies unreadable." });
  });

  it("words a failure with no field as a failed save, not a failed move", async () => {
    const failing: Intercept = (method) => (method === "job.update" ? new EngineError({ code: -32603, message: "the credential store is unavailable", data: { kind: "internal" } }) : undefined);
    const { form } = await open(NO_OPTIONS, failing);
    form.request.change({ cookies: { kind: "set", value: "a=1" } });

    await form.submit();

    expect(form.refused()).toEqual({ field: "sheet", text: "Couldn't save the changes: the credential store is unavailable." });
  });
});
