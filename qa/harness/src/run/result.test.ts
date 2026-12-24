import { describe, expect, it } from "vitest";
import { scoreRun, type CheckResult, type CheckVerdict, type ScenarioResult, type Severity } from "./result.ts";

function check(verdict: CheckVerdict, severity?: Severity): CheckResult {
  return { id: "1.1", docRefs: [], expected: "", observed: "", verdict, severity, evidence: [] };
}

function run(checks: CheckResult[], isGoalReached = true, environmentFault?: string): ScenarioResult {
  return { id: "QA-X-01", title: "x", checks, isGoalReached, environmentFault };
}

describe("scoreRun follows the criteria's precedence", () => {
  it("is BLOCKED on an environment fault whatever the checks say", () => {
    expect(scoreRun(run([check("PASS")], true, "VM did not boot")).verdict).toBe("BLOCKED");
  });

  it("is BLOCKED when no check could be evaluated", () => {
    expect(scoreRun(run([check("BLOCKED"), check("BLOCKED")])).verdict).toBe("BLOCKED");
  });

  it("is NOT BUILT only when every check is", () => {
    expect(scoreRun(run([check("NOT BUILT")])).verdict).toBe("NOT BUILT");
    expect(scoreRun(run([check("NOT BUILT"), check("PASS")])).verdict).toBe("PASS");
  });

  it("is FAIL on an S1 even when the goal was reached", () => {
    expect(scoreRun(run([check("PASS"), check("FAIL", "S1")])).verdict).toBe("FAIL");
  });

  it("is FAIL when the goal was not reached", () => {
    expect(scoreRun(run([check("PASS")], false)).verdict).toBe("FAIL");
  });

  it("is PARTIAL when the goal was reached with a lesser FAIL", () => {
    expect(scoreRun(run([check("PASS"), check("FAIL", "S3")])).verdict).toBe("PARTIAL");
  });

  it("scores PASS over checks less NOT BUILT and UNCLEAR, counting BLOCKED against it, and marks UNCLEAR provisional", () => {
    const scored = scoreRun(run([check("PASS"), check("BLOCKED"), check("NOT BUILT"), check("UNCLEAR")]));
    expect(scored.score).toEqual({ passed: 1, scored: 2 });
    expect(scored.isProvisional).toBe(true);
  });
});
