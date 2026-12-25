// The scenario of Start with default settings pressed after another window
// started the engine (#462).

import type { Scenario } from "./scenario";

/** The scenarios built on `base`, a scenario with everything in it. */
export function startedElsewhereScenarios(base: Scenario) {
  return {
    "start-failed-config-elsewhere": {
      ...base,
      description: "The engine refuses an invalid config.toml, and another window starts it just before Start with default settings is pressed here: the settings are kept and the window joins (#462).",
      connection: { kind: "refused", cause: "config.toml line 4: unknown key.", reason: "invalidConfiguration", startedElsewhere: true },
    },
  } satisfies Record<string, Scenario>;
}
