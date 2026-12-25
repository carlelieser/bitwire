// The Start failed screen for a start the engine refused, each cause as
// the shell words it (FEATURES "Engine connection").

import type { Scenario } from "./scenario";

/** The scenarios built on `base`, a scenario with everything in it. */
export function startFailedScenarios(base: Scenario) {
  return {
    "start-failed-newer": {
      ...base,
      description: "The data is newer than this version; checking for updates finds one.",
      connection: { kind: "refused", cause: "This version is older than your data. Update Bitwire.", reason: "newerData" },
      updateResult: { kind: "ready", version: "0.2.0" },
    },
    "start-failed-config": {
      ...base,
      description: "The engine refuses an invalid config.toml.",
      connection: { kind: "refused", cause: "config.toml line 4: unknown key.", reason: "invalidConfiguration" },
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
      },
    },
  } satisfies Record<string, Scenario>;
}
