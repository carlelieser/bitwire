import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { ErrorData } from "../engine/rpc.gen";
import { refusalOf } from "./credentialRefusal";

const refused = (data: Partial<ErrorData>, message = "the engine's own words") => new EngineError({ code: 1104, message, data: { kind: "invalid_input", ...data } });

describe("refusalOf", () => {
  it("puts a refusal under the field its path names, in the window's words", () => {
    expect(refusalOf(refused({ field: "credentials", path: "credentials.userName" })).place).toBe("userName");
    expect(refusalOf(refused({ field: "credentials", path: "credentials.password" })).place).toBe("password");
    expect(refusalOf(refused({ field: "credentials", path: "credentials.token" })).place).toBe("token");
    expect(refusalOf(refused({ field: "credentials", path: "credentials.userName" })).text).not.toContain("the engine's own words");
  });

  it("puts a refusal of the credentials as a whole under the permission to send them unencrypted", () => {
    const found = refusalOf(refused({ field: "credentials", path: "credentials" }));

    expect(found.place).toBe("unencrypted");
    expect(found.text).toBe("This link is not encrypted, so a sign-in can only be sent to it if you allow that.");
  });

  it("words a keychain that failed from the detail, not the message", () => {
    const locked = refusalOf(new EngineError({ code: 1301, message: "locked: User interaction is not allowed", data: { kind: "storage", error: { kind: "storage", detail: "credentials_unavailable" } } }));
    const unreadable = refusalOf(new EngineError({ code: 1301, message: "odd", data: { kind: "storage", error: { kind: "storage", detail: "credentials_unreadable" } } }));

    expect(locked).toEqual({ text: "Bitwire couldn't reach the system keychain to keep the sign-in. Unlock it, then try again." });
    expect(unreadable.text).toBe("Bitwire can't keep the sign-in: the system keychain holds its key in a form it can't read.");
  });

  it("shows the engine's reason for a refusal it has no words for", () => {
    expect(refusalOf(refused({ field: "headers", path: "headers[0].name" }, "a header"))).toEqual({ text: "a header" });
    expect(refusalOf(refused({}, "something new"))).toEqual({ text: "something new" });
  });
});
