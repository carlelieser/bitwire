import { scoreRun, type ScenarioResult } from "./result.ts";

export type RunIdentity = {
  mainCommit: string;
  platform: string;
  osVersion: string;
  snapshot: string;
  harnessCommit: string;
  build: string;
  /** The earlier build some scenarios make a data folder with (the config's `olderBuildDir`), when one is set. */
  olderBuild?: string;
  startedAt: string;
  beside: string;
};

const ARM64_NOTE = "Only arm64 builds are exercised; x64 Windows and Linux are not covered by this run (A-48 Q5).";
const METHOD_NOTE =
  "Keys and desktop clicks are real input events from the hypervisor; clicks on the app's elements go through WebDriver; " +
  "the engine is read (never driven) for evidence and waits.";

/** The run report (criteria §6): identity, one line per scenario, then every check with its evidence. */
export function renderReport(identity: RunIdentity, results: ScenarioResult[]): string {
  const lines = [
    `# QA run ${identity.startedAt} · ${identity.platform} · main ${identity.mainCommit}`,
    "",
    `- Build: ${buildLabel(identity.build)}`,
    ...(identity.olderBuild ? [`- Earlier build, for scenarios that open a data folder an earlier version made: ${buildLabel(identity.olderBuild)}`] : []),
    `- OS: ${identity.osVersion}; VM snapshot \`${identity.snapshot}\``,
    `- Harness: ${identity.harnessCommit}`,
    `- Ran beside (A-99): ${identity.beside}`,
    `- ${ARM64_NOTE}`,
    `- ${METHOD_NOTE}`,
    ...welcomeNote(results),
    "",
    "| Scenario | Verdict | Score |",
    "| --- | --- | --- |",
    ...results.map(summaryRow),
    "",
  ];
  for (const result of results) lines.push(...detail(result));
  return lines.join("\n");
}

/** Names the scenarios whose launch left the welcome flow by **Skip setup**, and those with a launch that never showed which screen it was; no line when there is none. */
function welcomeNote(results: ScenarioResult[]): string[] {
  const skipped = results.filter((result) => (result.welcomeSkips ?? 0) > 0).map((result) => result.id);
  const undecided = results.filter((result) => (result.undecidedLaunches ?? 0) > 0).map((result) => result.id);
  return [
    ...(skipped.length > 0 ? [`- Welcome flow skipped at launch (**Skip setup**, by the harness): ${skipped.join(", ")}`] : []),
    ...(undecided.length > 0 ? [`- A launch showed neither the welcome flow, the main window nor Start failed within 30 s, and the scenario went on: ${undecided.join(", ")}`] : []),
  ];
}

/** The build as `builds/<commit>/<platform>`: a report is public, so it never carries the host's folders. */
export function buildLabel(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  const from = parts.lastIndexOf("builds");
  return (from >= 0 ? parts.slice(from) : parts.slice(-2)).join("/");
}

function summaryRow(result: ScenarioResult): string {
  const scored = scoreRun(result);
  const provisional = scored.isProvisional ? " (provisional)" : "";
  return `| ${result.id} ${result.title} | ${scored.verdict}${provisional} | ${scored.score.passed}/${scored.score.scored} |`;
}

function detail(result: ScenarioResult): string[] {
  const lines = [`## ${result.id}: ${result.title}`, ""];
  if (result.environmentFault) lines.push(`Environment fault: ${result.environmentFault}`, "");
  lines.push(`Goal reached: ${result.isGoalReached ? "yes" : "no"}`, "");
  for (const check of result.checks) {
    const severity = check.severity ? ` · ${check.severity}` : "";
    lines.push(`### Check ${check.id}: ${check.verdict}${severity}`, "");
    lines.push(`- Expected: ${check.expected}`);
    for (const ref of check.docRefs) lines.push(`- Doc: ${ref}`);
    lines.push("- Observed:", "", "```", check.observed.trim(), "```");
    if (check.evidence.length) lines.push(`- Evidence: ${check.evidence.map((file) => `\`${result.id}/${file}\``).join(", ")}`);
    lines.push("");
  }
  return lines;
}
