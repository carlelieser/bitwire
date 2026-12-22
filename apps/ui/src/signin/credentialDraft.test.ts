import { describe, expect, it } from "vitest";

import { credentialsOf, EMPTY_DRAFT, isFilled } from "./credentialDraft";

describe("isFilled", () => {
  it("needs a user name for a password, which may be empty", () => {
    expect(isFilled("password", { ...EMPTY_DRAFT, password: "x" })).toBe(false);
    expect(isFilled("password", { ...EMPTY_DRAFT, userName: " " })).toBe(false);
    expect(isFilled("password", { ...EMPTY_DRAFT, userName: "ann" })).toBe(true);
  });

  it("needs a token for a token", () => {
    expect(isFilled("token", { ...EMPTY_DRAFT, userName: "ann" })).toBe(false);
    expect(isFilled("token", { ...EMPTY_DRAFT, token: "abc" })).toBe(true);
  });
});

describe("credentialsOf", () => {
  const draft = { userName: "ann", password: " pa ss ", token: " tok " };

  it("sends the password as typed and no permission for an encrypted link", () => {
    expect(credentialsOf("password", draft, false)).toEqual({ scheme: "password", userName: "ann", password: " pa ss " });
  });

  it("sends a token without the spaces around it", () => {
    expect(credentialsOf("token", draft, false)).toEqual({ scheme: "bearer", token: "tok" });
  });

  it("allows an unencrypted link only when the person did", () => {
    expect(credentialsOf("token", draft, true)).toEqual({ scheme: "bearer", token: "tok", allowUnencrypted: true });
    expect(credentialsOf("password", draft, true)).toMatchObject({ allowUnencrypted: true });
  });
});
