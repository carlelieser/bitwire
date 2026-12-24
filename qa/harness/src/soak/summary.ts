import type { SessionRecord } from "./session.ts";

/** SPEC §8 targets by tier, as fractions (qa/soak.md §5). */
export const TARGETS = {
  "v0.1": { crashFree: 0.995, completed: 0.97 },
  "v1.0": { crashFree: 0.999, completed: 0.99 },
} as const;

export type Tier = keyof typeof TARGETS;

export type SoakCounts = {
  sessions: number;
  crashFree: number;
  hangs: number;
  jobsStarted: number;
  jobsCompleted: number;
  /** OS crash records naming Bitwire in a session with no process finding: UNCLEAR, for the architect. */
  unmatchedCrashRecords: number;
};

/** A session is crash-free with no process finding of its own and none found at the next start (soak.md §2). */
export function isCrashFree(record: SessionRecord): boolean {
  return !record.finding && !record.laterFinding;
}

export function countSessions(records: SessionRecord[]): SoakCounts {
  const sum = (pick: (record: SessionRecord) => number) => records.reduce((total, record) => total + pick(record), 0);
  return {
    sessions: records.length,
    crashFree: records.filter(isCrashFree).length,
    hangs: records.filter((record) => record.hang).length,
    jobsStarted: sum((record) => record.jobsStarted),
    jobsCompleted: sum((record) => record.jobsCompleted),
    unmatchedCrashRecords: records.filter((record) => record.crashRecords.length > 0 && isCrashFree(record)).length,
  };
}

/** The percentage to one decimal place, rounded down, so a result is never shown above what it reached. */
function percent(part: number, whole: number): string {
  return whole === 0 ? "—" : `${(Math.floor((part / whole) * 1000) / 10).toFixed(1)} %`;
}

function verdict(part: number, whole: number, target: number): "PASS" | "FAIL" {
  return whole > 0 && part / whole >= target ? "PASS" : "FAIL";
}

/** The gate lines of the soak summary: each metric's count, percentage, and verdict against the tier's target. */
export function gateLines(counts: SoakCounts, tier: Tier): string[] {
  const target = TARGETS[tier];
  const crashFree = `${counts.crashFree} of ${counts.sessions} (${percent(counts.crashFree, counts.sessions)})`;
  const completed = `${counts.jobsCompleted} of ${counts.jobsStarted} (${percent(counts.jobsCompleted, counts.jobsStarted)})`;
  return [
    `| Crash-free sessions | ${crashFree} | ≥ ${target.crashFree * 100} % | ${verdict(counts.crashFree, counts.sessions, target.crashFree)} |`,
    `| Downloads completing without manual retry | ${completed} | ≥ ${target.completed * 100} % | ${verdict(counts.jobsCompleted, counts.jobsStarted, target.completed)} |`,
  ];
}

/** A hang's reason without the command line a failed guest command repeats: its first and last lines. */
function shortHang(hang?: string): string | undefined {
  if (!hang) return undefined;
  const lines = hang.split("\n").filter((line) => line.trim());
  const first = (lines[0] ?? "").replace(/: Command failed: ssh .*/, "");
  return lines.length > 1 ? `${first.slice(0, 160)} … ${lines.at(-1)}` : first;
}

function findingLines(records: SessionRecord[]): string[] {
  const listed = records.filter((record) => !isCrashFree(record) || record.hang || record.crashRecords.length > 0);
  if (listed.length === 0) return ["None."];
  return listed.map((record) => {
    const parts = [record.finding, record.laterFinding, shortHang(record.hang), ...record.crashRecords].filter(Boolean);
    const evidence = record.hangEvidence ? ` (evidence: ${record.hangEvidence.join(", ")})` : "";
    return `- Session ${record.number} (${record.workload}, quit ${record.quit}): ${parts.join("; ").replaceAll("\n", "; ")}${evidence}`;
  });
}

/** The soak summary (qa/soak.md §5) for one part of one platform's soak. */
export function renderSummary(heading: { title: string; tier: Tier; note: string }, records: SessionRecord[]): string {
  const counts = countSessions(records);
  return [
    `# ${heading.title}`,
    "",
    heading.note,
    "",
    "| Metric | Result | Target | Verdict |",
    "| --- | --- | --- | --- |",
    ...gateLines(counts, heading.tier),
    "",
    `Hangs: ${counts.hangs}. OS crash records with no process finding (UNCLEAR): ${counts.unmatchedCrashRecords}.`,
    "",
    "## Sessions not crash-free, hangs, and crash records",
    "",
    ...findingLines(records),
    "",
  ].join("\n");
}
