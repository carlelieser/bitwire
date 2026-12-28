// Tests, their support, the check itself, the build script that regenerates `rpc.gen.ts` and the dev-only `src/preview/` are left out; the release build never holds the preview (`src/testing/previewImports.test.ts`, `src/preview/guard.ts`).

/** Not named like tests, but test support, the check itself, or a build script. */
export const SUPPORT = [
  "src/add/pluginHarness.tsx",
  "src/design/css.ts",
  "src/design/tokens.ts",
  "src/engine/codegen.ts",
  "src/i18n/catalogueModule.ts",
  "src/i18n/allowlist.ts",
  "src/i18n/literalRules.ts",
  "src/i18n/literalSources.ts",
  "src/i18n/literals.fixtures.ts",
  "src/i18n/literals.ts",
];

const SUPPORT_FOLDERS = ["src/testing/", "src/preview/"];

export function isScannedSource(path: string): boolean {
  const isSource = path.endsWith(".ts") || path.endsWith(".tsx");
  const isTest = /\.test\.tsx?$/.test(path) || SUPPORT_FOLDERS.some((folder) => path.startsWith(folder));
  return isSource && !isTest && !SUPPORT.includes(path);
}

const NOT_WORDING = [/^src\/i18n\/.*\.allowlist\.json$/, /\/__fixtures__\//, /^src\/limits\/rateLabels\.json$/];

export function isScannedJson(path: string): boolean {
  return path.endsWith(".json") && !NOT_WORDING.some((pattern) => pattern.test(path));
}

/** Assumes one entry per line, as the wording files are written. */
export function jsonWordingLines(text: string): number[] {
  return text.split("\n").flatMap((line, index) => (/^\s*"[^"]*"\s*:\s*"[^"]*\p{L}[^"]*"\s*,?\s*$/u.test(line) ? [index + 1] : []));
}
