// The two development-only test locales, generated from en-US (P-80 point 7,
// A-150): en-XA is accented, 40% longer and bracketed, so text outside the
// catalogue and text that clips show at a glance; ar-XB is English under
// right-to-left marks, for the mirrored layout. Never committed, never in a
// release build.

import { FluentResource } from "@fluent/bundle";
import type { Expression, Message, Pattern, PatternElement, Term } from "@fluent/bundle/esm/ast.js";

import { writeEntries } from "./ftlWrite.ts";

export type TestLocale = "en-XA" | "ar-XB";

export const TEST_LOCALES: readonly TestLocale[] = ["en-XA", "ar-XB"];

/** What opens and closes every en-XA message; a release build holding it fails (`vite.config.ts`). */
export const PSEUDO_BRACKETS = { open: "⟦", close: "⟧" } as const;

const ACCENTED: Readonly<Record<string, string>> = {
  a: "å", b: "ƀ", c: "ç", d: "ð", e: "é", f: "ƒ", g: "ĝ", h: "ĥ", i: "î", j: "ĵ", k: "ķ", l: "ļ", m: "ɱ",
  n: "ñ", o: "ö", p: "þ", q: "ǫ", r: "ŕ", s: "š", t: "ţ", u: "û", v: "ṽ", w: "ŵ", x: "ẋ", y: "ý", z: "ž",
  A: "Å", B: "Ɓ", C: "Ç", D: "Ð", E: "É", F: "Ƒ", G: "Ĝ", H: "Ĥ", I: "Î", J: "Ĵ", K: "Ķ", L: "Ļ", M: "Ṁ",
  N: "Ñ", O: "Ö", P: "Þ", Q: "Ǫ", R: "Ŕ", S: "Š", T: "Ţ", U: "Û", V: "Ṽ", W: "Ŵ", X: "Ẋ", Y: "Ý", Z: "Ž",
};

/** How much longer en-XA text is than English (P-80 point 6). */
const LONGER_BY = 0.4;

const RIGHT_TO_LEFT_OVERRIDE = "\u202e";
const POP_DIRECTIONAL_FORMATTING = "\u202c";

/** Accented, and 40% longer by a filler that wraps like words, before any blank the text ends with. */
export function accented(text: string): string {
  const words = text.trimEnd();
  const length = Math.ceil(words.trim().length * LONGER_BY);
  const filler = length === 0 ? "" : ` ${Array.from({ length }, (_, index) => (index % 5 === 4 ? " " : "~")).join("")}`;
  return [...words].map((character) => ACCENTED[character] ?? character).join("") + filler + text.slice(words.length);
}

/** English that reads right to left, as an RTL language's text does, by an override alone: the left and right marks are the ones copied text never carries (P-125). */
export function rightToLeft(text: string): string {
  return text.trim() === "" ? text : `${RIGHT_TO_LEFT_OVERRIDE}${text}${POP_DIRECTIONAL_FORMATTING}`;
}

/** The test locale's catalogue text, from one en-US catalogue text. */
export function pseudoSource(source: string, locale: TestLocale): string {
  return writeEntries(new FluentResource(source).body.map((entry) => pseudoEntry(entry, locale)));
}

function pseudoEntry<Entry extends Message | Term>(entry: Entry, locale: TestLocale): Entry {
  const change = (pattern: Pattern) => (locale === "en-XA" ? bracketed(mapPattern(pattern, accented)) : mapPattern(pattern, rightToLeft));
  const attributes = Object.fromEntries(Object.entries(entry.attributes).map(([name, pattern]) => [name, change(pattern)]));
  return { ...entry, value: entry.value === null ? null : change(entry.value), attributes };
}

function bracketed(pattern: Pattern): Pattern {
  return [PSEUDO_BRACKETS.open, ...(typeof pattern === "string" ? [pattern] : pattern), PSEUDO_BRACKETS.close];
}

/** The pattern with each piece of its text changed; values placed in it and variant keys stay as they are. */
function mapPattern(pattern: Pattern, change: (text: string) => string): Pattern {
  if (typeof pattern === "string") {
    return change(pattern);
  }
  return pattern.map((element): PatternElement => (typeof element === "string" ? change(element) : mapExpression(element, change)));
}

function mapExpression(expression: Expression, change: (text: string) => string): Expression {
  if (expression.type !== "select") {
    return expression;
  }
  return { ...expression, variants: expression.variants.map((variant) => ({ ...variant, value: mapPattern(variant.value, change) })) };
}
