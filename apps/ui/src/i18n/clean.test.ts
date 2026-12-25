// P-125 item 3: the text of a catalogue sentence never carries a direction
// mark, whatever it places in it, in every locale the build holds.

import { FluentResource } from "@fluent/bundle";
import sources, { isStrict } from "virtual:bitwire-catalogue";
import { describe, expect, it } from "vitest";

import { createCatalogue, SOURCE_LOCALE } from "./catalogue";
import { TEST_LOCALES } from "./pseudo";

/** The isolates and the left and right marks. */
const MARKS = /[\u200E\u200F\u2066-\u2069]/u;
/** The isolates alone: a test locale's text carries its own right-to-left marks as the stand-in for a script that reads that way. */
const ISOLATES = /[\u2066-\u2069]/u;

/** A name that reads right to left, with marks of its own and a closing isolate, as a hostile one could. */
const HOSTILE = "\u200Fتقرير\u2069.pdf\u2068";

function messageIds(texts: readonly string[]): string[] {
  return texts.flatMap((text) => new FluentResource(text).body.flatMap((entry) => (entry.id.startsWith("-") ? [] : [entry.id])));
}

function argumentNames(texts: readonly string[]): string[] {
  return [...new Set(texts.flatMap((text) => [...text.matchAll(/\$([A-Za-z][\w-]*)/gu)].map((found) => found[1] ?? "")))];
}

describe("a catalogue sentence's text", () => {
  const english = sources[SOURCE_LOCALE] ?? [];
  const names = argumentNames(english);
  const asText = Object.fromEntries(names.map((name) => [name, HOSTILE]));
  const asNumber = Object.fromEntries(names.map((name) => [name, 2]));

  it.each(Object.keys(sources))("holds no direction mark in %s, with a number or a hostile name placed in it", (locale) => {
    const catalogue = createCatalogue(sources, { locale, region: SOURCE_LOCALE }, false);
    const pattern = TEST_LOCALES.some((test) => test === locale) ? ISOLATES : MARKS;

    const marked = messageIds(english).flatMap((id) => [id, ...[asText, asNumber].map((args) => catalogue.format(id, args))].filter((text) => pattern.test(text)));

    expect(marked).toEqual([]);
  });

  it("has messages to check, with arguments to place", () => {
    expect(messageIds(english).length).toBeGreaterThan(50);
    expect(names).toContain("file");
    expect(isStrict).toBe(true);
  });
});
