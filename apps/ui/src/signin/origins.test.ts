import { describe, expect, it } from "vitest";

import { maySendTo, originOf } from "./origins";

// The engine's cases (bw-core tests/credential_rules.rs, bw-adapter-http
// tests/sign_in_origins.rs): the link the credentials were given for, the
// origin that asks, and whether the engine sends them there.
const CASES: readonly [link: string, origin: string, isSent: boolean][] = [
  ["https://example.com/a", "http://example.com", false],
  ["http://example.com/a", "https://example.com", true],
  ["http://example.com/a", "https://example.com:443", true],
  ["http://example.com:80/a", "https://example.com", true],
  ["http://example.com/a", "https://files.example.com", false],
  ["http://example.com/a", "https://example.org", false],
  ["http://example.com:8080/a", "https://example.com", false],
  ["http://example.com:8080/a", "https://example.com:8443", false],
  ["http://example.com/a", "https://example.com:8443", false],
  ["http://example.com/a", "http://example.com", true],
  ["https://example.com/a", "https://example.com", true],
  ["https://a.example/go", "https://bank.example", false],
  ["https://example.com/a", "https://EXAMPLE.com:443", true],
];

describe("maySendTo", () => {
  it.each(CASES)("credentials for %s sent to %s: %s", (link, origin, isSent) => {
    expect(maySendTo(link, origin)).toBe(isSent);
  });

  it("sends nothing for a link or an origin that is no URL", () => {
    expect(maySendTo("magnet:?xt=urn:btih:abc", "https://example.com")).toBe(false);
    expect(maySendTo("https://example.com/a", "not an origin")).toBe(false);
  });
});

describe("originOf", () => {
  it("is the scheme, host and port of a link, and nothing for text that is no link", () => {
    expect(originOf("https://files.example.com:8443/a?b=c")).toBe("https://files.example.com:8443");
    expect(originOf("not a link")).toBeUndefined();
  });
});
