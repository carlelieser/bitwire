// The text language is chosen once, before the first render.

import sources, { isStrict } from "virtual:bitwire-catalogue";

import { type Catalogue, type CatalogueChoice, createCatalogue, SOURCE_LOCALE } from "./catalogue";
import type { MessageArgs } from "./formats";
import type { Sentence } from "./sentence";

const RIGHT_TO_LEFT: ReadonlySet<string> = new Set(["ar-XB"]);

/** Where the document's language is not the locale's own tag. */
const DOCUMENT_LANGUAGE: Readonly<Record<string, string>> = { "en-US": "en" };

// Tests skip `startLocale`, so the region is en-US's too and no test depends on the machine's.
let active: Catalogue = createCatalogue(sources, { locale: SOURCE_LOCALE, region: SOURCE_LOCALE }, isStrict);

export function availableLocales(): string[] {
  return Object.keys(sources);
}

export function directionOf(locale: string): "ltr" | "rtl" {
  return RIGHT_TO_LEFT.has(locale) ? "rtl" : "ltr";
}

export function localeFromAddress(search: string): string {
  const asked = new URLSearchParams(search).get("locale");
  return asked !== null && asked in sources ? asked : SOURCE_LOCALE;
}

/** Call before the first render. */
export function startLocale(choice: CatalogueChoice, root: HTMLElement): void {
  active = createCatalogue(sources, choice, isStrict);
  root.lang = DOCUMENT_LANGUAGE[choice.locale] ?? choice.locale;
  root.dir = directionOf(choice.locale);
}

export function message(id: string, args?: MessageArgs): string {
  return active.format(id, args);
}

/** Keeps each value apart, for the page to show in its own direction run. */
export function sentence(id: string, args?: MessageArgs): Sentence {
  return active.sentence(id, args);
}
