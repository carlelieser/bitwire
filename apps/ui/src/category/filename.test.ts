import { describe, expect, it } from "vitest";

import { sanitizeName } from "./filename";

// Which category a cleaned name is in is checked by the cases shared with the engine (api/category-cases.json).
describe("the name the engine saves a file under", () => {
  it("is in NFC", () => {
    expect(sanitizeName("cafe\u0301.txt")).toBe("caf\u00e9.txt");
  });

  it("is cut at 255 bytes on a whole character", () => {
    expect(sanitizeName(`${"\u00e9".repeat(200)}.zip`)).toBe("\u00e9".repeat(127));
  });

  it("leaves out characters that draw nothing", () => {
    expect(sanitizeName("re\u200bport\ufeff.p\u00addf\u2060")).toBe("report.pdf");
  });

  it("leaves them out before it composes the name", () => {
    expect(sanitizeName("cafe\u200b\u0301.txt")).toBe("caf\u00e9.txt");
  });

  it("judges a joiner before NFC reorders the marks beside it", () => {
    expect(sanitizeName("\u0915\u094d\u093c\u200c")).toBe("\u0915\u093c\u094d");
  });
});
