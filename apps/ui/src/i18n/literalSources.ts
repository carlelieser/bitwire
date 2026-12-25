// Which files under `src` the literal check reads (A-150 addendum, P-80): all
// source a person's screen can come from, `.ts` and `.tsx` alike, and the
// JSON that holds person-facing wording. Tests, their support, the check
// itself and the dev-only preview (`src/preview/`, which the release build
// never holds: `src/testing/previewImports.test.ts` is the gate that fails any
// shipped import of it, and `src/preview/guard.ts`, run by the release build,
// a backstop) are left out; nothing else is.

/** Files that are test support or the check itself, though they are not named like tests; each by its exact path. */
export const SUPPORT = [
  "src/add/pluginHarness.tsx",
  "src/i18n/allowlist.ts",
  "src/i18n/literalRules.ts",
  "src/i18n/literalSources.ts",
  "src/i18n/literals.fixtures.ts",
  "src/i18n/literals.ts",
];

/** Where a test, its support or the dev-only preview lives. */
const SUPPORT_FOLDERS = ["src/testing/", "src/preview/"];

/** A `.ts` or `.tsx` file the check reads, as `src/<path>`. */
export function isScannedSource(path: string): boolean {
  const isSource = path.endsWith(".ts") || path.endsWith(".tsx");
  const isTest = /\.test\.tsx?$/.test(path) || SUPPORT_FOLDERS.some((folder) => path.startsWith(folder));
  return isSource && !isTest && !SUPPORT.includes(path);
}

/** JSON that is not wording: the allowlists, recorded engine calls for tests, and the unit table the shell shares (`rateLabels.json`). */
const NOT_WORDING = [/^src\/i18n\/.*\.allowlist\.json$/, /\/__fixtures__\//, /^src\/limits\/rateLabels\.json$/];

/** A JSON file the check reads for wording, as `src/<path>`. */
export function isScannedJson(path: string): boolean {
  return path.endsWith(".json") && !NOT_WORDING.some((pattern) => pattern.test(path));
}

/** The lines of a JSON file that give a key a string with a letter in it: one entry per line, as the wording files are written. */
export function jsonWordingLines(text: string): number[] {
  return text.split("\n").flatMap((line, index) => (/^\s*"[^"]*"\s*:\s*"[^"]*\p{L}[^"]*"\s*,?\s*$/u.test(line) ? [index + 1] : []));
}
