import { describe, expect, it } from "vitest";

import { BARE_SHA256_LABEL, parseChecksum, readChecksum } from "./text";

const label = (text: string) => {
  const read = readChecksum(text);
  return read.kind === "recognized" ? read.label : read.kind;
};

describe("readChecksum", () => {
  it("names a bare digest by its length", () => {
    expect([32, 40, 128].map((digits) => label("a".repeat(digits)))).toEqual(["MD5", "SHA-1", "SHA-512"]);
  });

  it("says how to mark a bare digest as long as SHA-256's as BLAKE3", () => {
    expect(BARE_SHA256_LABEL).toMatch(/^SHA-256 .*blake3:/);
    expect(label(" " + "a".repeat(64))).toBe(BARE_SHA256_LABEL);
  });

  it("reads the algorithm from a prefix, in any case and with or without a dash", () => {
    expect([`SHA-256:${"a".repeat(64)}`, `sha256:${"A".repeat(64)}`, `sha1:${"a".repeat(40)}`, `md5:${"a".repeat(32)}`, `sha512:${"a".repeat(128)}`].map(label)).toEqual(["SHA-256", "SHA-256", "SHA-1", "MD5", "SHA-512"]);
  });

  it("needs the prefix for BLAKE3, whose digests are as long as SHA-256's", () => {
    expect(label(`BLAKE3:${"0".repeat(64)}`)).toBe("BLAKE3");
    expect(label(`sha256:${"0".repeat(64)}`)).toBe("SHA-256");
  });

  it("shows a plugin's algorithm as typed, with any even-length digest", () => {
    expect(label(" xxh3:00ff ")).toBe("xxh3");
    expect(label("XXH-3: 00ff")).toBe("XXH-3");
  });

  it("names the algorithm as the engine does: built-in without dashes, a plugin's with them", () => {
    expect(parseChecksum(`SHA-256:${"a".repeat(64)}`)?.algorithm).toBe("sha256");
    expect(parseChecksum("XXH-128:00ff")?.algorithm).toBe("xxh-128");
  });

  it("is no checksum when blank", () => {
    expect([label(""), label("  \n ")]).toEqual(["none", "none"]);
  });

  it("refuses what the engine refuses", () => {
    const refused = ["abc", "a".repeat(50), `sha256:${"a".repeat(40)}`, "sha256:", "xxh3:", "12:ab", `sha 256:${"a".repeat(64)}`, "xxh3:0f0", "xxh3:zz", `${"g".repeat(64)}`, ":abcd"];
    expect(refused.map(label)).toEqual(refused.map(() => "malformed"));
  });

  it("trims what Rust trims, and no more", () => {
    expect(label(`\u0085${"a".repeat(32)}`)).toBe("MD5");
    expect(label(`\uFEFF${"a".repeat(32)}`)).toBe("malformed");
  });
});
