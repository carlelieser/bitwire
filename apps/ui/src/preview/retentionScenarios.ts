// The scenarios of Settings → Downloads → **Keep history**.

import { retentionJobs } from "./retentionJobs";
import type { Scenario } from "./scenario";
import { withRetention } from "./settings";

/** The scenarios built on `base`, a scenario with everything in it. */
export function retentionScenarios(base: Scenario) {
  return {
    "history-retention": {
      ...base,
      description: "Settings → Downloads: **Keep history** is Forever, with 12 finished downloads, the oldest 400 days old and the newest a day: 30 days removes 7 of them, 5 items removes 7, 500 items none.",
      jobs: retentionJobs,
    },
    "history-retention-stored": {
      ...base,
      description: "Settings → Downloads: **Keep history** is 400 days, set in the window, over the same 12 finished downloads, so a shorter time asks first and a longer one is set at once.",
      jobs: retentionJobs,
      settings: withRetention("400d", { layer: "stored" }),
    },
    "settings-held": {
      ...base,
      description: "The engine takes 6 s to answer every settings change, removal, re-download and queue deletion, as a held one does: a confirmation that waits on it (Keep history, over the 12 finished downloads of `history-retention`; any section's **Restore defaults**, **Reset all settings**, **Clear completed**, an overwrite, a skipped certificate check; a category's **Remove**; a download's **Remove** or **Re-download**; a queue's **Delete**) can be seen waiting.",
      jobs: retentionJobs,
      settingsMs: 6_000,
    },
    "history-retention-clock": {
      ...base,
      description: "The engine is still watching the computer's clock: 30 days removes 7 finished downloads now and 3 more once Bitwire has confirmed the clock, after about 20 minutes of running; 401 days removes none now and 3 then.",
      jobs: retentionJobs,
      clockWatch: { more: 3, remainingSeconds: 1_150 },
    },
    "history-retention-variable": {
      ...base,
      description: "Settings → Downloads: **Keep history** is 30 days, set by a variable, so the window cannot change it; `policy-locked` locks it at 90 days.",
      jobs: retentionJobs,
      settings: withRetention("30d", { layer: "environment", origin: "BITWIRE_HISTORY_RETENTION" }),
    },
  } satisfies Record<string, Scenario>;
}
