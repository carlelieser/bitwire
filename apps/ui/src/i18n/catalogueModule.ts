// Test locales are generated only for the dev server and tests; a missing message throws there and falls back in a release build.

import { PSEUDO_BRACKETS, pseudoSource, TEST_LOCALES } from "./pseudo.ts";
import { SOURCE_LOCALE } from "./catalogue.ts";

export const CATALOGUE_MODULE = "virtual:bitwire-catalogue";

export function catalogueModule(english: readonly string[], isDevelopment: boolean): string {
  const generated = isDevelopment ? TEST_LOCALES.map((locale) => [locale, english.map((source) => pseudoSource(source, locale))]) : [];
  return `export const isStrict = ${String(isDevelopment)};\nexport default ${JSON.stringify(Object.fromEntries([[SOURCE_LOCALE, english], ...generated]))};\n`;
}

/** A release build must hold none of these. */
export function filesWithTestLocales(files: Readonly<Record<string, string>>): string[] {
  return Object.entries(files)
    .filter(([, text]) => text.includes(PSEUDO_BRACKETS.open))
    .map(([name]) => name);
}
