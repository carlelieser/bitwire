import type { CheckResult, CheckVerdict, Severity } from "./result.ts";

export type CheckSpec = {
  id: string;
  docRefs: string[];
  expected: string;
  /** The severity a FAIL of this check gets (criteria §4); required so every FAIL is rated. */
  severityIfFail: Severity;
};

type Observation = { observed: string; evidence: string[] };

/** Collects a scenario's checks as they are observed; a check never retries (criteria §3). */
export class Recorder {
  readonly checks: CheckResult[] = [];

  /** Records PASS when `isMet`, else FAIL at the spec's severity. */
  verify(spec: CheckSpec, observation: Observation & { isMet: boolean }): boolean {
    this.add(spec, observation.isMet ? "PASS" : "FAIL", observation);
    return observation.isMet;
  }

  /** Records a check whose documented outcome is ambiguous; it goes to the product owner or the architect. */
  unclear(spec: CheckSpec, observation: Observation): void {
    this.add(spec, "UNCLEAR", observation);
  }

  /** Records a check whose feature the docs say is not built yet (criteria §2); it is left out of the score. */
  notBuilt(spec: CheckSpec, observation: Observation): void {
    this.add(spec, "NOT BUILT", observation);
  }

  /** Blocks every listed check not yet recorded, naming the step or environment fault that stopped them. */
  blockRemaining(specs: CheckSpec[], reason: string): void {
    const done = new Set(this.checks.map((check) => check.id));
    for (const spec of specs) if (!done.has(spec.id)) this.add(spec, "BLOCKED", { observed: reason, evidence: [] });
  }

  private add(spec: CheckSpec, verdict: CheckVerdict, observation: Observation): void {
    this.checks.push({
      id: spec.id,
      docRefs: spec.docRefs,
      expected: spec.expected,
      observed: observation.observed,
      verdict,
      severity: verdict === "FAIL" ? spec.severityIfFail : undefined,
      evidence: observation.evidence,
    });
  }
}
