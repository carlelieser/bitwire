import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { countCoverage, renderCounts } from "./counts.ts";

/** Prints the counts, and with --write puts them in coverage.md between its count markers. */
const COVERAGE = join(import.meta.dirname, "..", "..", "..", "coverage.md");
const START = "<!-- counts:start -->";
const END = "<!-- counts:end -->";

const markdown = readFileSync(COVERAGE, "utf8");
const table = renderCounts(countCoverage(markdown));
console.log(table);
if (process.argv.includes("--write")) {
  const [before, rest] = markdown.split(START);
  const after = rest?.split(END)[1];
  if (before === undefined || after === undefined) throw new Error(`coverage.md has no ${START} … ${END} block`);
  writeFileSync(COVERAGE, `${before}${START}\n${table}\n${END}${after}`);
}
