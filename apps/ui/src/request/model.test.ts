import { describe, expect, it } from "vitest";

import { blankDraft, connectionsProblem, draftOf, entryOptions, type RequestDraft, requestParams, requestUpdate, type SavedRequest, savedOf } from "./model";

const typed = (more: Partial<RequestDraft>): RequestDraft => ({ ...blankDraft(), ...more });

const saved = (more: Partial<SavedRequest> = {}): SavedRequest => ({ headerNames: [], cookieNames: [], cookieCount: 0, userAgent: "", referrer: "", maxConnections: undefined, ...more });

describe("requestParams", () => {
  it("sends nothing for an untouched draft", () => {
    expect(requestParams(blankDraft())).toBeUndefined();
  });

  it("trims what was typed and leaves out empty rows and blank options", () => {
    const draft = typed({
      headers: { kind: "set", value: [{ name: " X-Token ", value: " abc " }, { name: "", value: "" }, { name: "Accept", value: "*/*" }] },
      cookies: { kind: "set", value: " session=1; theme=dark " },
      userAgent: " Agent/1 ",
      referrer: "  ",
    });

    expect(requestParams(draft)).toEqual({
      headers: [{ name: "X-Token", value: "abc" }, { name: "Accept", value: "*/*" }],
      cookies: "session=1; theme=dark",
      userAgent: "Agent/1",
    });
  });

  it("keeps a half-filled row so the engine can refuse it under Headers", () => {
    const draft = typed({ headers: { kind: "set", value: [{ name: "", value: "orphan" }] } });

    expect(requestParams(draft)).toEqual({ headers: [{ name: "", value: "orphan" }] });
  });

  it("gives a row its own options for its job.add entry, with its connection count", () => {
    expect(entryOptions(typed({ cookies: { kind: "set", value: " a=1 " }, connections: "4" }))).toEqual({ cookies: "a=1", maxConnections: 4 });
    expect(entryOptions(blankDraft())).toBeUndefined();
  });
});

describe("what a saved job shows", () => {
  const view = { headerNames: ["Authorization"], cookies: { count: 2, names: ["session"] }, userAgent: "Agent/1", referrerOrigin: "https://a.example" };

  it("holds names and counts only, and keeps what is saved until it is replaced or removed", () => {
    const read = savedOf(6, view);

    expect(read).toEqual({ headerNames: ["Authorization"], cookieNames: ["session"], cookieCount: 2, userAgent: "Agent/1", referrer: "https://a.example", maxConnections: 6 });
    expect(draftOf(read)).toEqual({ headers: { kind: "keep" }, cookies: { kind: "keep" }, userAgent: "Agent/1", referrer: "https://a.example", connections: "6" });
  });

  it("starts empty fields for what the job does not have", () => {
    expect(draftOf(savedOf(undefined, {}))).toEqual(blankDraft());
  });
});

describe("requestUpdate", () => {
  const start = saved({ headerNames: ["Authorization"], cookieNames: ["a"], cookieCount: 1, userAgent: "Agent/1", referrer: "https://a.example/", maxConnections: 4 });

  it("changes nothing for a draft that is what the job has", () => {
    expect(requestUpdate(draftOf(start), start)).toEqual({});
  });

  it("replaces headers and cookies with what was typed", () => {
    const draft = { ...draftOf(start), headers: { kind: "set" as const, value: [{ name: "X-Token", value: "t" }] }, cookies: { kind: "set" as const, value: "b=2" } };

    expect(requestUpdate(draft, start)).toEqual({ headers: [{ name: "X-Token", value: "t" }], cookies: "b=2" });
  });

  it("removes saved headers with an empty list and saved cookies with null", () => {
    const draft = { ...draftOf(start), headers: { kind: "clear" as const }, cookies: { kind: "clear" as const } };

    expect(requestUpdate(draft, start)).toEqual({ headers: [], cookies: null });
  });

  it("keeps what is saved when Replace was opened and nothing was typed", () => {
    const draft = { ...draftOf(start), headers: { kind: "set" as const, value: [{ name: "", value: "" }] }, cookies: { kind: "set" as const, value: "  " } };

    expect(requestUpdate(draft, start)).toEqual({});
  });

  it("sends a new user agent or referrer, and null for one emptied", () => {
    expect(requestUpdate({ ...draftOf(start), userAgent: "Agent/2", referrer: "" }, start)).toEqual({ userAgent: "Agent/2", referrer: null });
  });

  it("sends a connection count, and null for the default once a limit was saved", () => {
    expect(requestUpdate({ ...draftOf(start), connections: "8" }, start)).toEqual({ maxConnections: 8 });
    expect(requestUpdate({ ...draftOf(start), connections: "" }, start)).toEqual({ maxConnections: null });
    expect(requestUpdate({ ...draftOf(saved()), connections: "" }, saved())).toEqual({});
  });

  it("does not send a connection count that is not a whole number from 1 to 32", () => {
    expect(requestUpdate({ ...draftOf(start), connections: "40" }, start)).toEqual({});
    expect(connectionsProblem(typed({ connections: "40" }))).toBe("Enter a whole number from 1 to 32.");
    expect(connectionsProblem(typed({ connections: "" }))).toBeUndefined();
  });
});
