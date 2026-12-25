// The Start failed screen: when the engine keeps stopping (three failures
// in a row, the last a session that ended soon after it connected, #604,
// P-152; the shell gives no cause text, only how the last session ended),
// and what a restart from it brings back (P-159).

import type { Scenario } from "./scenario";

/** The scenarios built on `base`, a scenario with everything in it. */
export function startFailedScenarios(base: Scenario) {
  return {
    "start-failed-after-use": {
      ...base,
      description: "The engine goes away after 20 s and never comes back, so Start failed follows about 7 s later; a change sent before then waits unanswered until the engine goes. Open the add dialog and type in it, or press Delete on a download or on a queue's menu, then wait: **Restart engine** brings the window back as it was, the add dialog with its links and options, an open question closed, and a held one saying it may or may not have been done.",
      connection: { kind: "drops", afterMs: 20_000, holdsChanges: true },
    },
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
