import { describe, expect, it } from "vitest";

import { blankDraft, draftOf, entryOptions, requestParams, requestUpdate, type RequestDraft, savedOf } from "./model";
import { blankSignIn, hasLinkLogin, isUnencrypted, linkWithoutLogin, replacementOf, signInParams, signInSummary } from "./signIn";

const typed = (more: Partial<ReturnType<typeof blankSignIn>>): RequestDraft => ({ ...blankDraft(), signIn: { kind: "set", value: { ...blankSignIn(), ...more } } });
const none = savedOf(undefined, undefined);
const savedPassword = savedOf(undefined, { credentials: { scheme: "password", allowUnencrypted: false } });

describe("signInParams", () => {
  it("sends nothing while the chosen kind has nothing typed, and the other kind's text is never sent", () => {
    expect(signInParams(blankSignIn())).toBeUndefined();
    expect(signInParams({ ...blankSignIn(), token: "abc" })).toBeUndefined();
    expect(signInParams({ ...blankSignIn(), scheme: "bearer", userName: "ann", password: "pw" })).toBeUndefined();
  });

  it("sends a user name and password as typed, without trimming, and leaves out allowUnencrypted unless it is on", () => {
    expect(signInParams({ ...blankSignIn(), userName: " ann ", password: "p w " })).toEqual({ scheme: "password", userName: " ann ", password: "p w " });
    expect(signInParams({ ...blankSignIn(), userName: "ann", allowUnencrypted: true })).toEqual({ scheme: "password", userName: "ann", password: "", allowUnencrypted: true });
  });

  it("sends a token alone for the token kind", () => {
    expect(signInParams({ ...blankSignIn(), scheme: "bearer", token: "t0k-en=", password: "ignored" })).toEqual({ scheme: "bearer", token: "t0k-en=" });
  });

  it("sends a password typed without a user name, for the engine to refuse at the user name", () => {
    expect(signInParams({ ...blankSignIn(), password: "pw" })).toEqual({ scheme: "password", userName: "", password: "pw" });
  });
});

describe("a sign-in in the draft", () => {
  it("goes with a row's own job.add options and not with job.probe", () => {
    const draft = typed({ userName: "ann", password: "pw" });

    expect(entryOptions(draft)).toEqual({ credentials: { scheme: "password", userName: "ann", password: "pw" } });
    expect(requestParams(draft)).toBeUndefined();
  });

  it("is not in a row that has nothing typed", () => {
    expect(entryOptions(blankDraft())).toBeUndefined();
  });

  it("is sent by job.update only when something was typed over it or it is removed", () => {
    expect(requestUpdate(draftOf(none), none)).toEqual({});
    expect(requestUpdate(draftOf(savedPassword), savedPassword)).toEqual({});
    expect(requestUpdate(typed({ scheme: "bearer", token: "abc" }), savedPassword)).toEqual({ credentials: { scheme: "bearer", token: "abc" } });
    expect(requestUpdate({ ...draftOf(savedPassword), signIn: { kind: "clear" } }, savedPassword)).toEqual({ credentials: null });
  });

  it("sends nothing for a replacement that was begun and left empty", () => {
    expect(requestUpdate({ ...draftOf(savedPassword), signIn: { kind: "set", value: replacementOf(savedPassword.signIn) } }, savedPassword)).toEqual({});
  });

  it("starts a job's own as kept when it has one, and a replacement in its kind and say on http", () => {
    expect(draftOf(savedPassword).signIn).toEqual({ kind: "keep" });
    expect(draftOf(none).signIn).toEqual({ kind: "set", value: blankSignIn() });
    expect(replacementOf({ scheme: "bearer", allowUnencrypted: true })).toEqual({ ...blankSignIn(), scheme: "bearer", allowUnencrypted: true });
  });
});

describe("what a saved sign-in shows", () => {
  it("is its kind and whether http is allowed, in words, and nothing when there is none", () => {
    expect(signInSummary(undefined)).toBeUndefined();
    expect(signInSummary({ scheme: "password", allowUnencrypted: false })).toBe("A user name and password are saved. Neither is shown.");
    expect(signInSummary({ scheme: "bearer", allowUnencrypted: true })).toBe("A token is saved. It is not shown. It may be sent over an unencrypted link.");
  });
});

describe("a link", () => {
  it("is unencrypted when it is http", () => {
    expect(isUnencrypted("http://a.example/x")).toBe(true);
    expect(isUnencrypted("https://a.example/x")).toBe(false);
    expect(isUnencrypted(undefined)).toBe(false);
  });

  it("holds a login when it has a user name or a password, which are left out of what is shown", () => {
    expect(hasLinkLogin("https://ann:pw@a.example/x")).toBe(true);
    expect(hasLinkLogin("https://a.example/x")).toBe(false);
    expect(linkWithoutLogin("https://ann:pw@a.example/x?y=1")).toBe("https://a.example/x?y=1");
    expect(linkWithoutLogin("/Volumes/x/file.iso")).toBe("/Volumes/x/file.iso");
  });
});
