/** Check verdicts (qa/criteria.md §2). */
export type CheckVerdict = "PASS" | "FAIL" | "BLOCKED" | "NOT BUILT" | "UNCLEAR";

/** Run verdicts (qa/criteria.md §3). */
export type RunVerdict = "PASS" | "PARTIAL" | "FAIL" | "BLOCKED" | "NOT BUILT";

export type Severity = "S1" | "S2" | "S3" | "S4";

export type CheckResult = {
  id: string;
  docRefs: string[];
  expected: string;
  observed: string;
  verdict: CheckVerdict;
  severity?: Severity;
  evidence: string[];
};

export type ScenarioResult = {
  id: string;
  title: string;
  checks: CheckResult[];
  isGoalReached: boolean;
  environmentFault?: string;
  /** How many of the scenario's launches showed the welcome flow and left it by **Skip setup**; absent when none did. */
  welcomeSkips?: number;
  /** How many of its launches showed neither the welcome flow, the main window nor Start failed within 30 s; absent when none did. */
  undecidedLaunches?: number;
};

export type ScoredRun = {
  verdict: RunVerdict;
  isProvisional: boolean;
  score: { passed: number; scored: number };
};

/** Scores a scenario run by the precedence of qa/criteria.md §3: the first rule that applies decides. */
export function scoreRun(result: ScenarioResult): ScoredRun {
  const verdicts = result.checks.map((check) => check.verdict);
  const scored = verdicts.filter((verdict) => verdict !== "NOT BUILT" && verdict !== "UNCLEAR").length;
  const passed = verdicts.filter((verdict) => verdict === "PASS").length;
  const isProvisional = verdicts.includes("UNCLEAR");
  return { verdict: runVerdict(result), isProvisional, score: { passed, scored } };
}

function runVerdict(result: ScenarioResult): RunVerdict {
  const checks = result.checks;
  const isNothingEvaluated = checks.every((check) => check.verdict === "BLOCKED");
  if (result.environmentFault !== undefined || isNothingEvaluated) return "BLOCKED";
  if (checks.every((check) => check.verdict === "NOT BUILT")) return "NOT BUILT";
  const hasCritical = checks.some((check) => check.verdict === "FAIL" && check.severity === "S1");
  if (hasCritical || !result.isGoalReached) return "FAIL";
  if (checks.some((check) => check.verdict === "FAIL")) return "PARTIAL";
  return "PASS";
}
