import { describe, expect, it } from "vitest";

import type { AuthScheme, FailureDetail, JobErrorView } from "../engine/rpc.gen";
import { askedKinds, askOf, kindsFor, MAX_REALM_CHARS, shownRealm } from "./ask";

const LINK = "https://files.example.com/a.iso";

function failure(detail: FailureDetail | undefined, schemes: AuthScheme[] = ["basic"], origin = "https://files.example.com"): JobErrorView {
  return { kind: "auth_required", ...(detail === undefined ? {} : { detail }), challenge: { origin, schemes } };
}

describe("kindsFor", () => {
  it("offers a password whenever Basic or Digest is offered, and a token beside it when Bearer is too", () => {
    expect(kindsFor(["basic"])).toEqual(["password"]);
    expect(kindsFor(["digest"])).toEqual(["password"]);
    expect(kindsFor(["bearer", "basic"])).toEqual(["password", "bearer"]);
    expect(kindsFor(["digest", "bearer"])).toEqual(["password", "bearer"]);
  });

  it("offers a token alone when Bearer is all that is offered", () => {
    expect(kindsFor(["bearer"])).toEqual(["bearer"]);
  });

  it("offers nothing when no scheme Bitwire answers is offered", () => {
    expect(kindsFor([])).toEqual([]);
  });
});

describe("askedKinds", () => {
  it("is offered for a needed or refused sign-in, and for an auth_required without a detail that carries a challenge", () => {
    expect(askedKinds(failure("sign_in_needed"))).toEqual(["password"]);
    expect(askedKinds(failure("sign_in_rejected"))).toEqual(["password"]);
    expect(askedKinds(failure(undefined))).toEqual(["password"]);
  });

  it("is not offered for an auth_required that carries no challenge to answer", () => {
    expect(askedKinds({ kind: "auth_required" })).toEqual([]);
    expect(askedKinds({ kind: "auth_required", detail: "sign_in_needed" })).toEqual([]);
  });

  it("is not offered for a sign-in the job's credentials may not go to, a proxy's, or another failure", () => {
    expect(askedKinds(failure("sign_in_not_sent"))).toEqual([]);
    expect(askedKinds(failure("proxy_sign_in_needed"))).toEqual([]);
    expect(askedKinds({ kind: "network" })).toEqual([]);
    expect(askedKinds(undefined)).toEqual([]);
  });

  it("is not offered when the server offered nothing that can be answered", () => {
    expect(askedKinds(failure("sign_in_needed", []))).toEqual([]);
  });
});

describe("askOf", () => {
  it("names the link's origin as the one that receives the sign-in, with the realm, and no warning over https", () => {
    const error: JobErrorView = { kind: "auth_required", detail: "sign_in_needed", challenge: { origin: "https://files.example.com", schemes: ["basic"], realm: "Ann's files" } };

    expect(askOf(error, LINK)).toEqual({ kinds: ["password"], receiver: "https://files.example.com", realm: "Ann's files", isUnencrypted: false });
  });

  it("asks nothing when a site the link's credentials never go to asked, as after a redirect", () => {
    expect(askOf(failure("sign_in_needed", ["basic"], "https://bank.example"), "https://a.example/go")).toBeUndefined();
    expect(askOf(failure("sign_in_needed", ["basic"], "http://files.example.com"), LINK)).toBeUndefined();
  });

  it("names the receiver and the https upgrade that asked, for an http link moved to https on its host", () => {
    const ask = askOf(failure("sign_in_needed", ["basic"], "https://files.example.com"), "http://files.example.com/a.iso");

    expect(ask).toEqual({ kinds: ["password"], receiver: "http://files.example.com", upgradedTo: "https://files.example.com", isUnencrypted: true });
  });

  it("warns when the link is http", () => {
    const ask = askOf(failure("sign_in_needed", ["basic"], "http://files.example.com"), "http://files.example.com/a.iso");

    expect(ask?.isUnencrypted).toBe(true);
    expect(ask?.upgradedTo).toBeUndefined();
  });

  it("takes a default port and a different spelling of the same origin for the receiver itself", () => {
    expect(askOf(failure("sign_in_needed", ["basic"], "https://FILES.example.com:443"), LINK)?.upgradedTo).toBeUndefined();
  });

  it("shows the realm without what would hide or reorder it", () => {
    const error: JobErrorView = { kind: "auth_required", detail: "sign_in_needed", challenge: { origin: "https://files.example.com", schemes: ["basic"], realm: "a\u202Eb\u200Bc" } };

    expect(askOf(error, LINK)?.realm).toBe("abc");
  });

  it("asks nothing where no sign-in is offered", () => {
    expect(askOf(failure("sign_in_not_sent"), LINK)).toBeUndefined();
  });
});

// Each class of character a realm could hide behind, named by what it is.
const UNSHOWN: readonly [what: string, text: string][] = [
  ["a right-to-left override", "\u202E"],
  ["a left-to-right isolate", "\u2066"],
  ["a pop directional isolate", "\u2069"],
  ["a left-to-right mark", "\u200E"],
  ["an Arabic letter mark", "\u061C"],
  ["a zero-width space", "\u200B"],
  ["a zero-width non-joiner", "\u200C"],
  ["a zero-width joiner", "\u200D"],
  ["a word joiner", "\u2060"],
  ["a byte order mark", "\uFEFF"],
  ["a soft hyphen", "\u00AD"],
  ["a line separator", "\u2028"],
  ["a paragraph separator", "\u2029"],
  ["a line feed", "\n"],
  ["a bell", "\u0007"],
];

describe("shownRealm", () => {
  it.each(UNSHOWN)("leaves out %s", (_what, text) => {
    expect(shownRealm(`Ann${text}'s files`)).toBe("Ann's files");
  });

  it("keeps at most as many characters as the engine does, counting each as one", () => {
    expect(shownRealm("😀".repeat(MAX_REALM_CHARS + 10))).toBe("😀".repeat(MAX_REALM_CHARS));
  });

  it("is nothing when nothing shown is left", () => {
    expect(shownRealm("\u200B\u202E")).toBeUndefined();
    expect(shownRealm(undefined)).toBeUndefined();
  });
});

describe("shownRealm, where a character joins", () => {
  it("keeps a joiner inside an emoji sequence", () => {
    expect(shownRealm("\u{1F469}\u200D\u{1F4BB} lab")).toBe("\u{1F469}\u200D\u{1F4BB} lab");
  });

  it("leaves out a joiner the cut parted from what it joins", () => {
    const realm = `${"a".repeat(MAX_REALM_CHARS - 2)}\u{1F469}\u200D\u{1F4BB}`;
    expect(shownRealm(realm)).toBe(`${"a".repeat(MAX_REALM_CHARS - 2)}\u{1F469}`);
  });
});
