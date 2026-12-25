// The Start failed screen when the engine keeps stopping: three failures
// in a row, the last a session that ended soon after it connected (#604,
// P-152). The shell gives no cause text, only how the last session ended.

import type { Scenario } from "./scenario";

/** The scenarios built on `base`, a scenario with everything in it. */
export function keepsStoppingScenarios(base: Scenario) {
  return {
    "start-failed-keeps-stopping": {
      ...base,
      description: "The engine stopped soon after it started three times in a row, the last by SIGSEGV, and saved a crash report: the sentence says so, with the signal on a line of its own.",
      connection: { kind: "refused", cause: "", reason: "engineKeepsStopping", endedBy: { kind: "signal", signal: "SIGSEGV" }, hasCrashReport: true },
    },
    "start-failed-keeps-stopping-exit": {
      ...base,
      description: "The engine stopped soon after it started three times in a row, the last with exit code 101, and saved no crash report.",
      connection: { kind: "refused", cause: "", reason: "engineKeepsStopping", endedBy: { kind: "exit", code: 101 }, hasCrashReport: false },
    },
    "start-failed-keeps-stopping-unknown": {
      ...base,
      description: "The engine stopped soon after it started three times in a row, and the shell did not start it, so how it ended is unknown: no detail line.",
      connection: { kind: "refused", cause: "", reason: "engineKeepsStopping", endedBy: { kind: "unknown" }, hasCrashReport: false },
    },
  } satisfies Record<string, Scenario>;
}
