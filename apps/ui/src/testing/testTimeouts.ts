// A test passes or fails the same way on any machine, however slow, so none
// carries a time limit of its own: a longer limit hides work that depends on
// the machine's speed instead of removing it (CONTRIBUTING.md, "Tests"). This
// finds the ways a vitest limit is raised.

/** Files that raise a limit, by path from `apps/ui`, each with the reason. Empty: no test needs one. */
export const ALLOWED_OVERRIDES: Readonly<Record<string, string>> = {};

/** How a limit is raised: in the config, for every test, or on one test or a block of them. */
const OVERRIDES: readonly RegExp[] = [
  /\b(?:testTimeout|hookTimeout|teardownTimeout)\b/,
  /\bvi\.setConfig\b/,
  /\btimeout\s*:/,
  /^\s*\}\s*,\s*\d[\d_.]*\s*\)\s*;?\s*$/,
  /\b(?:it|test|describe)(?:\.\w+)*\(.*,\s*\d[\d_.]*\)\s*;?\s*$/,
];

/** The lines of `text` that raise a limit, from 1. */
export function overrideLines(text: string): number[] {
  return text
    .split("\n")
    .flatMap((line, index) => (OVERRIDES.some((override) => override.test(line)) ? [index + 1] : []));
}

/** What is wrong with `files` (text by path), given the files `allowed` to raise a limit and why. */
export function checkOverrides(files: Readonly<Record<string, string>>, allowed: Readonly<Record<string, string>>): string[] {
  const found = Object.entries(files).map(([path, text]) => [path, overrideLines(text)] as const);
  const unlisted = found.filter(([path, lines]) => lines.length > 0 && allowed[path] === undefined).map(([path, lines]) => `${path}:${lines.join(",")} raises a time limit; make the test count its work instead`);
  const unexplained = Object.entries(allowed).filter(([, reason]) => reason.trim() === "").map(([path]) => `${path} is allowed to raise a time limit without a reason`);
  const stale = Object.keys(allowed).filter((path) => !found.some(([file, lines]) => file === path && lines.length > 0)).map((path) => `${path} is allowed to raise a time limit but does not`);
  return [...unlisted, ...unexplained, ...stale];
}
