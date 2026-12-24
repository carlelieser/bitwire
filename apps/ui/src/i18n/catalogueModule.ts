// The catalogue as the build hands it to the UI: en-US always, and the test
// locales generated from it only for the dev server and the tests, never for
// a release build (A-150). The same split makes a missing message throw off a
// release build and fall back in one.

import { PSEUDO_BRACKETS, pseudoSource, TEST_LOCALES } from "./pseudo.ts";
import { SOURCE_LOCALE } from "./catalogue.ts";

/** The module the UI imports its catalogue from (`src/env.d.ts`). */
export const CATALOGUE_MODULE = "virtual:bitwire-catalogue";

/** The module's code: whether messages are strict, and the FTL texts by locale, from en-US's texts. */
export function catalogueModule(english: readonly string[], isDevelopment: boolean): string {
  const generated = isDevelopment ? TEST_LOCALES.map((locale) => [locale, english.map((source) => pseudoSource(source, locale))]) : [];
  return `export const isStrict = ${String(isDevelopment)};\nexport default ${JSON.stringify(Object.fromEntries([[SOURCE_LOCALE, english], ...generated]))};\n`;
}

/** The output files that hold a test locale's text: none may, in a release build. */
export function filesWithTestLocales(files: Readonly<Record<string, string>>): string[] {
  return Object.entries(files)
    .filter(([, text]) => text.includes(PSEUDO_BRACKETS.open))
    .map(([name]) => name);
}
