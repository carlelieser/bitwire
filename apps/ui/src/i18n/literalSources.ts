// Which files under `src` the literal check reads (A-150 addendum, P-80): all
// source a person's screen can come from, `.ts` and `.tsx` alike, and the
// JSON that holds person-facing wording. Tests, their support and the check's
// own fixtures are left out; nothing else is.

/** A `.ts` or `.tsx` file the check reads, as `src/<path>`. */
export function isScannedSource(path: string): boolean {
  const isSource = path.endsWith(".ts") || path.endsWith(".tsx");
  const isTest = /\.test\.tsx?$/.test(path) || path.startsWith("src/testing/") || path.endsWith(".fixtures.ts");
  return isSource && !isTest;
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
