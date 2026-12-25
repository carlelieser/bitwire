import { describe, expect, it } from "vitest";

import { createCatalogue } from "./catalogue";
import { joinWords, plain, sentenceFromIsolated } from "./sentence";

const SOURCES = { "en-US": ["saved-as = Saved as { $file }.\nboth = { $a } and { $b }\nnone = Nothing placed"] };
const catalogue = createCatalogue(SOURCES, { locale: "en-US" }, true);

describe("a sentence", () => {
  it("keeps fixed text and each placed value apart, with no mark in either", () => {
    const sentence = catalogue.sentence("both", { a: "x.txt", b: "y.txt" });

    expect(sentence.parts).toEqual([
      { text: "x.txt", isValue: true },
      { text: " and ", isValue: false },
      { text: "y.txt", isValue: true },
    ]);
    expect(sentence.text).toBe("x.txt and y.txt");
    expect(String(sentence)).toBe("x.txt and y.txt");
  });

  it("drops the marks a value holds, so the ones around it are all there are", () => {
    const sentence = catalogue.sentence("saved-as", { file: "\u2069\u200Fa\u2068.txt" });

    expect(sentence.parts).toEqual([
      { text: "Saved as ", isValue: false },
      { text: "a.txt", isValue: true },
      { text: ".", isValue: false },
    ]);
  });

  it("is plain text when nothing is placed in it", () => {
    expect(catalogue.sentence("none").parts).toEqual([{ text: "Nothing placed", isValue: false }]);
    expect(catalogue.format("saved-as", { file: "" })).toBe("Saved as .");
  });

  it("reads Fluent's output as one value where isolates nest, and a stray closing isolate as nothing", () => {
    expect(sentenceFromIsolated("a \u2068b \u2068c\u2069 d\u2069 e\u2069").parts).toEqual([
      { text: "a ", isValue: false },
      { text: "b c d", isValue: true },
      { text: " e", isValue: false },
    ]);
  });

  it("joins with a space, keeping every value apart, and stays plain text among plain texts", () => {
    const joined = joinWords(catalogue.sentence("saved-as", { file: "a" }), "Then.");

    expect(plain(joined)).toBe("Saved as a. Then.");
    expect(typeof joined).toBe("object");
    expect(joinWords("One.", "Two.")).toBe("One. Two.");
  });
});
