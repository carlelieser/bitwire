import { describe, expect, it } from "vitest";

import type { AuthScheme, FailureDetail, JobErrorView } from "../engine/rpc.gen";
import { askedKind, askOf, kindFor } from "./ask";

const LINK = "https://files.example.com/a.iso";

function failure(detail: FailureDetail | undefined, schemes: AuthScheme[] = ["basic"], origin = "https://files.example.com"): JobErrorView {
  return { kind: "auth_required", ...(detail === undefined ? {} : { detail }), challenge: { origin, schemes } };
}

describe("kindFor", () => {
  it("asks for a password whenever Basic or Digest is offered, whatever else is", () => {
    expect(kindFor(["basic"])).toBe("password");
    expect(kindFor(["digest"])).toBe("password");
    expect(kindFor(["bearer", "basic"])).toBe("password");
    expect(kindFor(["digest", "bearer"])).toBe("password");
  });

  it("asks for a token only when Bearer is all that is offered", () => {
    expect(kindFor(["bearer"])).toBe("token");
  });

  it("asks for nothing when no scheme Bitwire answers is offered", () => {
    expect(kindFor([])).toBeUndefined();
  });
});

describe("askedKind", () => {
  it("is offered for a needed or refused sign-in, and for an auth_required without a detail that carries a challenge", () => {
    expect(askedKind(failure("sign_in_needed"))).toBe("password");
    expect(askedKind(failure("sign_in_rejected"))).toBe("password");
    expect(askedKind(failure(undefined))).toBe("password");
  });

  it("is not offered for an auth_required that carries no challenge to answer", () => {
    expect(askedKind({ kind: "auth_required" })).toBeUndefined();
    expect(askedKind({ kind: "auth_required", detail: "sign_in_needed" })).toBeUndefined();
  });

  it("is not offered for a sign-in the job's credentials may not go to, a proxy's, or another failure", () => {
    expect(askedKind(failure("sign_in_not_sent"))).toBeUndefined();
    expect(askedKind(failure("proxy_sign_in_needed"))).toBeUndefined();
    expect(askedKind({ kind: "network" })).toBeUndefined();
    expect(askedKind(undefined)).toBeUndefined();
  });

  it("is not offered when the server offered nothing that can be answered", () => {
    expect(askedKind(failure("sign_in_needed", []))).toBeUndefined();
  });
});

describe("askOf", () => {
  it("names the link's origin as the one that receives the sign-in, with the realm, and no warning over https", () => {
    const error: JobErrorView = { kind: "auth_required", detail: "sign_in_needed", challenge: { origin: "https://files.example.com", schemes: ["basic"], realm: "Ann's files" } };

    expect(askOf(error, LINK)).toEqual({ kind: "password", receiver: "https://files.example.com", realm: "Ann's files", isUnencrypted: false });
  });

  it("asks nothing when a site the link's credentials never go to asked, as after a redirect", () => {
    expect(askOf(failure("sign_in_needed", ["basic"], "https://bank.example"), "https://a.example/go")).toBeUndefined();
    expect(askOf(failure("sign_in_needed", ["basic"], "http://files.example.com"), LINK)).toBeUndefined();
  });

  it("names the receiver and the https upgrade that asked, for an http link moved to https on its host", () => {
    const ask = askOf(failure("sign_in_needed", ["basic"], "https://files.example.com"), "http://files.example.com/a.iso");

    expect(ask).toEqual({ kind: "password", receiver: "http://files.example.com", upgradedTo: "https://files.example.com", isUnencrypted: true });
  });

  it("warns when the link is http", () => {
    const ask = askOf(failure("sign_in_needed", ["basic"], "http://files.example.com"), "http://files.example.com/a.iso");

    expect(ask?.isUnencrypted).toBe(true);
    expect(ask?.upgradedTo).toBeUndefined();
  });

  it("takes a default port and a different spelling of the same origin for the receiver itself", () => {
    expect(askOf(failure("sign_in_needed", ["basic"], "https://FILES.example.com:443"), LINK)?.upgradedTo).toBeUndefined();
  });

  it("leaves out bidirectional controls that would reorder the realm", () => {
    const error: JobErrorView = { kind: "auth_required", detail: "sign_in_needed", challenge: { origin: "https://files.example.com", schemes: ["basic"], realm: "a\u202Eb\u2066c" } };

    expect(askOf(error, LINK)?.realm).toBe("abc");
  });

  it("asks nothing where no sign-in is offered", () => {
    expect(askOf(failure("sign_in_not_sent"), LINK)).toBeUndefined();
  });
});
