/** Per-milestone counts of qa/coverage.md's rows, for the PM's milestone close (rows with a verdict, passing, failing). */

export const PLATFORMS = ["macOS", "Windows", "Linux"] as const;
type Platform = (typeof PLATFORMS)[number];

/** FEATURES' tier tag for each ROADMAP milestone the project is managed to (MVP is v0.1; the release gate is v0.1's Release line). */
const MILESTONE_OF_TIER: Record<string, string> = { MVP: "v0.1", "Release gate": "v0.1", "v0.2": "v0.2", "v0.3": "v0.3" };

const VERDICTS = ["NOT BUILT", "PARTIAL", "PASS", "FAIL", "BLOCKED", "UNCLEAR"] as const;
type Verdict = (typeof VERDICTS)[number];

export type Tally = { rows: number; withVerdict: number; passing: number; failing: number };
export type Counts = Map<string, Record<Platform, Tally>>;

/** The verdict a cell opens with, or undefined for `—` or text with no verdict. */
export function cellVerdict(cell: string): Verdict | undefined {
  const text = cell.trim();
  return VERDICTS.find((verdict) => text.startsWith(verdict));
}

function emptyTallies(): Record<Platform, Tally> {
  const tally = () => ({ rows: 0, withVerdict: 0, passing: 0, failing: 0 });
  return { macOS: tally(), Windows: tally(), Linux: tally() };
}

function addCell(tally: Tally, verdict: Verdict | undefined): void {
  tally.rows += 1;
  if (verdict === undefined) return;
  tally.withVerdict += 1;
  if (verdict === "PASS") tally.passing += 1;
  if (verdict === "FAIL" || verdict === "PARTIAL") tally.failing += 1;
}

/** Counts the coverage table's rows by milestone and platform; rows of other tiers are left out. */
export function countCoverage(markdown: string): Counts {
  const lines = markdown.split("\n");
  const header = lines.find((line) => line.startsWith("| Doc reference"));
  if (header === undefined) throw new Error("coverage.md has no table header starting with | Doc reference");
  const names = header.split("|").map((name) => name.trim());
  const tierAt = names.indexOf("Tier");
  const counts: Counts = new Map();
  for (const line of lines.filter((row) => row.startsWith("| ") && row !== header)) {
    const cells = line.split("|");
    const milestone = MILESTONE_OF_TIER[cells[tierAt]?.trim() ?? ""];
    if (milestone === undefined) continue;
    const tallies = counts.get(milestone) ?? emptyTallies();
    for (const platform of PLATFORMS) addCell(tallies[platform], cellVerdict(cells[names.indexOf(platform)] ?? ""));
    counts.set(milestone, tallies);
  }
  return counts;
}

/** The counts as a Markdown table, one line per milestone and platform. */
export function renderCounts(counts: Counts): string {
  const lines = ["| Milestone | Platform | Rows | With a verdict | Passing | Failing |", "| --- | --- | --- | --- | --- | --- |"];
  for (const [milestone, tallies] of [...counts].sort(([a], [b]) => a.localeCompare(b))) {
    for (const platform of PLATFORMS) {
      const t = tallies[platform];
      lines.push(`| ${milestone} | ${platform} | ${t.rows} | ${t.withVerdict} | ${t.passing} | ${t.failing} |`);
    }
  }
  return lines.join("\n");
}
