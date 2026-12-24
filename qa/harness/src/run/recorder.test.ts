import { describe, expect, it } from "vitest";
import { Recorder, type CheckSpec } from "./recorder.ts";

const spec: CheckSpec = { id: "2.1", docRefs: ["FEATURES §F-5.2"], expected: "exit 0", severityIfFail: "S2" };

describe("Recorder.notBuilt", () => {
  it("records NOT BUILT with no severity, keeping what was observed", () => {
    const record = new Recorder();
    record.notBuilt(spec, { observed: "exit 2", evidence: ["commands.txt"] });
    expect(record.checks).toEqual([{ id: "2.1", docRefs: ["FEATURES §F-5.2"], expected: "exit 0", observed: "exit 2", verdict: "NOT BUILT", severity: undefined, evidence: ["commands.txt"] }]);
  });

  it("leaves a NOT BUILT check alone when the rest are blocked", () => {
    const record = new Recorder();
    record.notBuilt(spec, { observed: "exit 2", evidence: [] });
    record.blockRemaining([spec], "step failed");
    expect(record.checks.map((check) => check.verdict)).toEqual(["NOT BUILT"]);
  });
});
