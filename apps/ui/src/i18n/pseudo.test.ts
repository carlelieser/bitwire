import { FluentResource } from "@fluent/bundle";
import { describe, expect, it } from "vitest";

import { createCatalogue } from "./catalogue";
import { catalogueModule, filesWithTestLocales } from "./catalogueModule";
import { writeEntries } from "./ftlWrite";
import { accented, pseudoSource } from "./pseudo";

const isolated = (value: string) => `\u2068${value}\u2069`;

const SOURCE = `
saved-as = Saved as { $file }.
downloads = { $count ->
    [one] { $count } download
   *[other] { $count } downloads
}
`;

/** Every construct the writer meets: terms, attributes, functions, literals, escapes, and several lines. */
const EVERY_FORM = `
-brand = Bitwire
    .short = BW
title = { -brand(case: "upper") } app
labelled =
    .aria-label = Remove { $name }
braces = Use {"{"} and {"}"} as text, and {"\\\\"} with {"\\""}.
lines = First line
    {"["}second{"]"} line
    {"*"}third
picked = { $count ->
    [0] none
    [one] { NUMBER($count, minimumFractionDigits: 1) } item
   *[other] { $count } items
}
other-message = See { title } and { labelled.aria-label }
`;

function formatAll(source: string, locale: string): Record<string, string> {
  const ids = new FluentResource(source).body.filter((entry) => !entry.id.startsWith("-")).map((entry) => entry.id);
  const catalogue = createCatalogue({ [locale]: [source] }, { locale, region: "en-US" }, false);
  return Object.fromEntries(ids.map((id) => [id, catalogue.format(id, { file: "a.txt", count: 2, name: "x" })]));
}

describe("the FTL writer", () => {
  it("writes back what it read: every message formats as before", () => {
    const written = writeEntries(new FluentResource(EVERY_FORM).body);

    expect(formatAll(written, "en-US")).toEqual(formatAll(EVERY_FORM, "en-US"));
    expect(Object.keys(formatAll(written, "en-US"))).toEqual(["title", "labelled", "braces", "lines", "picked", "other-message"]);
  });
});

describe("the test locales", () => {
  it("are generated the same way every time", () => {
    expect(pseudoSource(SOURCE, "en-XA")).toBe(pseudoSource(SOURCE, "en-XA"));
    expect(pseudoSource(SOURCE, "en-XA")).toBe("saved-as = ⟦Šåṽéð åš ~~~~ { $file }. ~⟧\ndownloads = ⟦{ $count ->\n     [one] { $count } ðöŵñļöåð ~~~~\n    *[other] { $count } ðöŵñļöåðš ~~~~\n    }⟧\n");
  });

  it("accent en-XA, lengthen it by 40%, bracket each message, and leave values and plural forms alone", () => {
    const pseudo = createCatalogue({ "en-XA": [pseudoSource(SOURCE, "en-XA")], "en-US": [SOURCE] }, { locale: "en-XA" }, true);

    expect(pseudo.format("saved-as", { file: "report.pdf" })).toBe(`⟦Šåṽéð åš ~~~~ ${isolated("report.pdf")}. ~⟧`);
    expect(pseudo.format("downloads", { count: 1 })).toBe(`⟦${isolated(`${isolated("1")} ðöŵñļöåð ~~~~`)}⟧`);
    expect(pseudo.format("downloads", { count: 2 })).toBe(`⟦${isolated(`${isolated("2")} ðöŵñļöåðš ~~~~`)}⟧`);
    expect([..."Saved as a file.", ..."Restart engine"].length * 1.4).toBeLessThanOrEqual([...accented("Saved as a file."), ...accented("Restart engine")].length);
  });

  it("set ar-XB's text right to left, with values in their own direction", () => {
    const pseudo = createCatalogue({ "ar-XB": [pseudoSource(SOURCE, "ar-XB")], "en-US": [SOURCE] }, { locale: "ar-XB" }, true);

    expect(pseudo.format("saved-as", { file: "report.pdf" })).toBe(`\u200f\u202eSaved as \u202c\u200f${isolated("report.pdf")}\u200f\u202e.\u202c\u200f`);
  });

  it("hold every en-US message, and stay out of a release build's catalogue", () => {
    const english = ["a = A", "b = B { $x }"];
    const development = JSON.parse(catalogueModule(english, true).replace(/^export const isStrict = true;\nexport default (.*);\n$/s, "$1")) as Record<string, string[]>;
    const release = catalogueModule(english, false);

    expect(Object.keys(development)).toEqual(["en-US", "en-XA", "ar-XB"]);
    expect(development["en-XA"]?.map((text) => new FluentResource(text).body.map((entry) => entry.id))).toEqual([["a"], ["b"]]);
    expect(release).toBe('export const isStrict = false;\nexport default {"en-US":["a = A","b = B { $x }"]};\n');
    expect(filesWithTestLocales({ "assets/index.js": release, "assets/leak.js": catalogueModule(english, true) })).toEqual(["assets/leak.js"]);
  });
});
