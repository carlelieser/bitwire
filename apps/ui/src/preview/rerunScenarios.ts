// The scenario of the welcome flow run again from Settings.

import type { Scenario } from "./scenario";
import { finishedSettings } from "./welcomeSettings";

/** The scenarios built on `base`, a scenario with everything in it. */
export function rerunScenarios(base: Scenario) {
  return {
    "welcome-rerun": {
      ...base,
      description: "A data folder the flow has been through, with downloads, a chosen folder (`/Volumes/Archive/Downloads`) and sorting on. Settings → General's Run setup again opens the flow in the main window (`?window=main`, in another tab) with those values; ending it returns to the view and selection the main window had. `bitwirePreview.engine.settingsPatch = () => Promise.reject(new Error(\"the disk is full\"))` in the main window's console makes **Done** show the re-run's refused-save alert.",
      settings: finishedSettings,
    },
  } satisfies Record<string, Scenario>;
}
