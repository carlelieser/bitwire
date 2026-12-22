import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { blankDraft, connectionsProblem, draftOf, optionsKey, type RequestDraft, requestParams, requestRefusal, requestUpdate, type SavedRequest, savedOf, withoutRefusal } from "./model";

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

  it("tells drafts with the same options from drafts with different ones", () => {
    const one = typed({ cookies: { kind: "set", value: "a=1" } });

    expect(optionsKey(one)).toBe(optionsKey(typed({ cookies: { kind: "set", value: " a=1 " } })));
    expect(optionsKey(one)).not.toBe(optionsKey(typed({ cookies: { kind: "set", value: "a=2" } })));
    expect(optionsKey(one)).not.toBe(optionsKey(typed({ connections: "4" })));
  });
});

describe("what a saved job shows", () => {
  const view = { headerNames: ["Authorization"], cookies: { count: 2, names: ["session"] }, userAgent: "Agent/1", referrer: "https://a.example/page" };

  it("holds names and counts only, and keeps what is saved until it is replaced or removed", () => {
    const read = savedOf(6, view);

    expect(read).toEqual({ headerNames: ["Authorization"], cookieNames: ["session"], cookieCount: 2, userAgent: "Agent/1", referrer: "https://a.example/page", maxConnections: 6 });
    expect(draftOf(read)).toEqual({ headers: { kind: "keep" }, cookies: { kind: "keep" }, userAgent: "Agent/1", referrer: "https://a.example/page", connections: "6" });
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

describe("requestRefusal", () => {
  const refusal = (data: object, message: string) => new EngineError({ code: 1104, message, data: { kind: "invalid_input", ...data } });

  it("puts the engine's message, exactly as sent, under the field it names", () => {
    const error = refusal({ field: "headers" }, "the Host header is set by Bitwire");

    expect(requestRefusal(error)).toEqual({ headers: "the Host header is set by Bitwire" });
  });

  it("leaves a failure that names no field to the caller", () => {
    expect(requestRefusal(refusal({}, "a file named x already exists"))).toBeUndefined();
    expect(requestRefusal(new Error("boom"))).toBeUndefined();
  });

  it("drops a refusal once its field is edited and keeps the others", () => {
    expect(withoutRefusal({ headers: "a", cookies: "b" }, "headers")).toEqual({ cookies: "b" });
  });
});
