// The Start failed screen: a start the engine refused, each cause as the
// shell words it (FEATURES "Engine connection"); when the engine keeps
// stopping (three failures in a row, the last a session that ended soon
// after it connected; the shell gives no cause text, only how
// the last session ended); and what a restart from it brings back.

import type { Scenario } from "./scenario";

export function startFailedScenarios(base: Scenario) {
  return {
    "start-failed-newer": {
      ...base,
      description: "The data is newer than this version; checking for updates finds one.",
      connection: { kind: "refused", cause: "This version is older than your data. Update Bitwire.", reason: "newerData" },
      updateResult: { kind: "ready", version: "0.2.0", notes: null, releaseUrl: "https://github.com/carlelieser/bitwire/releases/tag/v0.2.0" },
    },
    "start-failed-config": {
      ...base,
      description: "The engine refuses an invalid config.toml.",
      connection: { kind: "refused", cause: "config.toml line 4: unknown key.", reason: "invalidConfiguration" },
    },
    "start-failed-migration": {
      ...base,
      description: "The engine's migration of the database failed, so the Start failed screen offers Restore backup beside Restart engine.",
      connection: { kind: "refused", cause: "Bitwire's data could not be upgraded, so the engine did not start.", reason: "migrationFailed" },
    },
    "start-failed-policy": {
      ...base,
      description: "The organization's managed policy cannot be applied, so the engine does not start: the cause points to an administrator and only Restart engine is offered.",
      connection: {
        kind: "refused",
        cause: "Your organization's policy for Bitwire can't be applied: /etc/bitwire/policy.toml: connections.per_job must be 1 to 32. Contact your administrator.",
        reason: "invalidPolicy",
      },
    },
    "start-failed-foreign-link": {
      ...base,
      description: "A link on the way to the data folder belongs to another user, so the engine does not start (exit 80): the cause names the data folder and the link, both in full, and Restart engine is offered as for any start that failed (P-134).",
      connection: {
        kind: "refused",
        cause:
          "Bitwire can't use its data folder, /Users/preview/Library/Application Support/Bitwire, because /Users/preview/Library, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed.",
        reason: "other",
      },
    },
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
