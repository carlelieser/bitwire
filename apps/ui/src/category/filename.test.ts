import { describe, expect, it } from "vitest";

import { sanitizeName } from "./filename";

describe("the name the engine saves a file under", () => {
  it.each([
    ["report.pdf ", "report.pdf"],
    ["  report.pdf", "report.pdf"],
    ["movie.mkv.", "movie.mkv"],
    ["movie.mkv. . ", "movie.mkv"],
    ["a/b/report.pdf", "report.pdf"],
    ["C:\\temp\\report.pdf", "report.pdf"],
    ["rep\u0000ort.p\u0007df", "report.pdf"],
    ["re\u202eport.pdf", "report.pdf"],
    ["cafe\u0301.txt", "caf\u00e9.txt"],
  ])("makes %j into %j", (suggested, name) => {
    expect(sanitizeName(suggested)).toBe(name);
  });

  it.each(["", "   ", "...", "dir/", "a/.."])("falls back to download for %j", (suggested) => {
    expect(sanitizeName(suggested)).toBe("download");
  });

  it("cuts at 255 bytes on a whole character, then trims what the cut left at the end", () => {
    expect(sanitizeName(`${"a".repeat(300)}.zip`)).toBe("a".repeat(255));
    expect(sanitizeName(`${"\u00e9".repeat(200)}.zip`)).toBe("\u00e9".repeat(127));
    expect(sanitizeName(`${"a".repeat(253)}. zip`)).toBe("a".repeat(253));
  });
});
