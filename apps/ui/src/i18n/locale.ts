// The window's text language, chosen once before the first render, and the
// `message` function every screen calls (P-80, A-150).

import sources from "virtual:bitwire-catalogue";

import { type Catalogue, type CatalogueChoice, createCatalogue, SOURCE_LOCALE } from "./catalogue";
import type { MessageArgs } from "./formats";

/** Locales whose text reads right to left; the window mirrors for them. */
const RIGHT_TO_LEFT: ReadonlySet<string> = new Set(["ar-XB"]);

/** Strict off a release build, so a missing message fails a test or shows in development. */
const IS_STRICT = import.meta.env.DEV;

/** Until `startLocale`, which only tests skip, the region is en-US's too, so a test does not depend on the machine's. */
let active: Catalogue = createCatalogue(sources, { locale: SOURCE_LOCALE, region: SOURCE_LOCALE }, IS_STRICT);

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
  active = createCatalogue(sources, choice, IS_STRICT);
  root.lang = choice.locale;
  root.dir = directionOf(choice.locale);
}

/** The message `id` in the window's language, with `args` placed in it. */
export function message(id: string, args?: MessageArgs): string {
  return active.format(id, args);
}
