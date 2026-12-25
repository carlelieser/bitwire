// The window's text language, chosen once before the first render, and the
// `message` function every screen calls (P-80, A-150).

import sources, { isStrict } from "virtual:bitwire-catalogue";

import { type Catalogue, type CatalogueChoice, createCatalogue, SOURCE_LOCALE } from "./catalogue";
import type { MessageArgs } from "./formats";
import type { Sentence } from "./sentence";

/** Locales whose text reads right to left; the window mirrors for them. */
const RIGHT_TO_LEFT: ReadonlySet<string> = new Set(["ar-XB"]);

/** The document's language for a locale, where it is not the locale's own tag: v0.1's text is `en` (P-80 point 8). */
const DOCUMENT_LANGUAGE: Readonly<Record<string, string>> = { "en-US": "en" };

/** Until `startLocale`, which only tests skip, the region is en-US's too, so a test does not depend on the machine's. */
let active: Catalogue = createCatalogue(sources, { locale: SOURCE_LOCALE, region: SOURCE_LOCALE }, isStrict);

/** The locales this build carries: en-US, and the test locales off a release build. */
export function availableLocales(): string[] {
  return Object.keys(sources);
}

export function directionOf(locale: string): "ltr" | "rtl" {
  return RIGHT_TO_LEFT.has(locale) ? "rtl" : "ltr";
}

/** The locale an address asks for with `?locale=`, when this build carries it; en-US otherwise. */
export function localeFromAddress(search: string): string {
  const asked = new URLSearchParams(search).get("locale");
  return asked !== null && asked in sources ? asked : SOURCE_LOCALE;
}

/** Sets the text language for every later `message`, and the document's language and direction. Call before the first render. */
export function startLocale(choice: CatalogueChoice, root: HTMLElement): void {
  active = createCatalogue(sources, choice, isStrict);
  root.lang = DOCUMENT_LANGUAGE[choice.locale] ?? choice.locale;
  root.dir = directionOf(choice.locale);
}

/** The message `id` in the window's language, with `args` placed in it; the text holds no direction marks (P-125). */
export function message(id: string, args?: MessageArgs): string {
  return active.format(id, args);
}

/** As `message`, with each value placed in it kept apart, for the page to show in its own direction run (P-125). */
export function sentence(id: string, args?: MessageArgs): Sentence {
  return active.sentence(id, args);
}
