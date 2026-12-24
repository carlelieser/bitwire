// The app's messages, formatted with Fluent from the catalogue in `locales/`
// at the repository root (A-150, P-80).

import { FluentBundle, FluentResource } from "@fluent/bundle";

import { type MessageArgs, regionalArgs, regionalFunctions } from "./formats.ts";

/** The language every message is written in first; every other catalogue falls back to it. */
export const SOURCE_LOCALE = "en-US";

/** The catalogue's FTL texts, by locale. */
export type CatalogueSources = Readonly<Record<string, readonly string[]>>;

export interface CatalogueChoice {
  /** The text's language. */
  locale: string;
  /** The system's regional format for numbers and dates; the runtime's own when absent. */
  region?: string | undefined;
}

export interface Catalogue {
  readonly locale: string;
  /** The message `id` with `args` placed in it; each placed value is isolated in its own direction run. */
  format(id: string, args?: MessageArgs): string;
}

/** A strict catalogue throws on a missing message or argument, so a test fails; otherwise the message falls back to en-US, then to its id. */
export function createCatalogue(sources: CatalogueSources, choice: CatalogueChoice, isStrict: boolean): Catalogue {
  const own = bundleFor(sources, choice);
  const bundles = choice.locale === SOURCE_LOCALE ? [own] : [own, bundleFor(sources, { ...choice, locale: SOURCE_LOCALE })];
  return {
    locale: choice.locale,
    format: (id, args = {}) => (isStrict ? formatStrictly(own, id, regionalArgs(args, choice.region)) : formatLeniently(bundles, id, regionalArgs(args, choice.region))),
  };
}

function bundleFor(sources: CatalogueSources, choice: CatalogueChoice): FluentBundle {
  const texts = sources[choice.locale];
  if (texts === undefined) {
    throw new Error(`The catalogue has no locale ${choice.locale}`);
  }
  const bundle = new FluentBundle(choice.locale, { functions: regionalFunctions(choice.region) });
  for (const text of texts) {
    const [problem] = bundle.addResource(new FluentResource(text));
    if (problem !== undefined) {
      throw new Error(`The ${choice.locale} catalogue: ${problem.message}`);
    }
  }
  return bundle;
}

type FluentArgs = ReturnType<typeof regionalArgs>;

function formatStrictly(bundle: FluentBundle, id: string, args: FluentArgs): string {
  const pattern = bundle.getMessage(id)?.value;
  if (pattern === undefined || pattern === null) {
    throw new Error(`The ${bundle.locales[0] ?? ""} catalogue has no message ${id}`);
  }
  const errors: Error[] = [];
  const text = bundle.formatPattern(pattern, args, errors);
  const [problem] = errors;
  if (problem !== undefined) {
    throw new Error(`Formatting message ${id}: ${problem.message}`);
  }
  return text;
}

function formatLeniently(bundles: readonly FluentBundle[], id: string, args: FluentArgs): string {
  for (const bundle of bundles) {
    const pattern = bundle.getMessage(id)?.value;
    if (pattern !== undefined && pattern !== null) {
      return bundle.formatPattern(pattern, args, []);
    }
  }
  return id;
}
