import { describe, expect, it } from "vitest";

import { createCatalogue } from "./catalogue";

/** A value placed in a sentence, set apart in its own direction run. */
const isolated = (value: string) => `\u2068${value}\u2069`;

const ENGLISH = `
downloads = { $count ->
    [one] { $count } download
   *[other] { $count } downloads
}
saved-as = Your previous settings were saved as { $file }.
only-english = Only in English
share = { NUMBER($done, style: "percent", maximumFractionDigits: 0) }
day = { DATETIME($at, dateStyle: "long") }
exact = { NUMBER($n, minimumFractionDigits: 2, notation: "compact") }
`;

const ARABIC = `
downloads = { $count ->
    [zero] zero
    [one] one
    [two] two
    [few] few
    [many] many
   *[other] other
}
saved-as = { $file }
`;

const SOURCES = { "en-US": [ENGLISH], ar: [ARABIC] };

describe("the catalogue", () => {
  it("fails a test on a message it does not have, naming it", () => {
    const strict = createCatalogue(SOURCES, { locale: "en-US" }, true);

    expect(() => strict.format("no-such-message")).toThrow("The en-US catalogue has no message no-such-message");
  });

  it("falls back to English in a release build, then to the message's id", () => {
    const release = createCatalogue(SOURCES, { locale: "ar" }, false);

    expect(release.format("saved-as", { file: "x.toml" })).toBe("x.toml");
    expect(release.format("only-english")).toBe("Only in English");
    expect(release.format("no-such-message")).toBe("no-such-message");
  });

  it("fails a test on a missing argument, and keeps the rest of the sentence in a release build", () => {
    expect(() => createCatalogue(SOURCES, { locale: "en-US" }, true).format("saved-as")).toThrow("Formatting message saved-as: Unknown variable: $file");
    expect(createCatalogue(SOURCES, { locale: "en-US" }, false).format("saved-as")).toBe(`Your previous settings were saved as ${isolated("{$file}")}.`);
  });

  it("takes the form each count needs in English", () => {
    const english = createCatalogue(SOURCES, { locale: "en-US", region: "en-US" }, true);
    const forms = [0, 1, 2, 1_000].map((count) => english.format("downloads", { count }));

    expect(forms).toEqual([`${isolated("0")} downloads`, `${isolated("1")} download`, `${isolated("2")} downloads`, `${isolated("1,000")} downloads`]);
  });

  it("takes a language's own plural forms from its plural rules", () => {
    const arabic = createCatalogue(SOURCES, { locale: "ar" }, true);

    expect([0, 1, 2, 3, 11, 100].map((count) => arabic.format("downloads", { count }))).toEqual(["zero", "one", "two", "few", "many", "other"]);
  });

  it("formats numbers and dates in the system's regional format, and the plural form by the text's language", () => {
    const german = createCatalogue(SOURCES, { locale: "en-US", region: "de-DE" }, true);
    const at = Date.UTC(2026, 11, 24, 12);

    expect(german.format("downloads", { count: 1_234.5 })).toBe(`${isolated("1.234,5")} downloads`);
    expect(german.format("downloads", { count: 1 })).toBe(`${isolated("1")} download`);
    expect(german.format("share", { done: 0.49 })).toBe(new Intl.NumberFormat("de-DE", { style: "percent" }).format(0.49));
    expect(german.format("day", { at: new Date(at) })).toBe(new Intl.DateTimeFormat("de-DE", { dateStyle: "long" }).format(at));
  });

  it("takes only the options Fluent allows a message, and fails a test on an argument that is not a number or date", () => {
    const english = createCatalogue(SOURCES, { locale: "en-US", region: "en-US" }, true);

    expect(english.format("exact", { n: 1_234 })).toBe("1,234.00");
    expect(() => english.format("share", { done: "half" })).toThrow("Formatting message share: Invalid argument to NUMBER");
    expect(() => english.format("day", { at: "today" })).toThrow("Formatting message day: Invalid argument to DATETIME");
  });

  it("places an argument as text, isolated, whatever it holds", () => {
    const english = createCatalogue(SOURCES, { locale: "en-US" }, true);

    expect(english.format("saved-as", { file: "<b>رسالة</b>.toml" })).toBe(`Your previous settings were saved as ${isolated("<b>رسالة</b>.toml")}.`);
  });

  it("refuses a catalogue that gives one message twice, naming the locale", () => {
    expect(() => createCatalogue({ "en-US": ["a = one", "a = two"] }, { locale: "en-US" }, true)).toThrow('The en-US catalogue: Attempt to override an existing message: "a"');
    expect(() => createCatalogue({ "en-US": [] }, { locale: "fr" }, true)).toThrow("The catalogue has no locale fr");
  });
});
