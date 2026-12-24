// The scenarios of the add dialog's duplicate check going wrong.

import type { Scenario } from "./scenario";

/** The scenarios built on `base`, a scenario with everything in it. */
export function duplicateScenarios(base: Scenario) {
  return {
    "duplicate-check-refused": {
      ...base,
      description: "The add dialog's duplicate check is refused (`?window=main&add=1&text=` with a link): the info alert shows with Download enabled. The first two calls are refused (the second is the retry after 1 s) and the third, 2 s later, answers: the alert goes, and a link of a job that is there shows its duplicate line.",
      duplicateCheck: { kind: "refused", first: 2 },
    },
    "duplicate-check-refused-always": {
      ...base,
      description: "Every duplicate check of the add dialog is refused: the info alert stays, and the check is tried again after 1 s, doubling up to 30 s, for as long as the dialog is open; a change of the rows asks again at once.",
      duplicateCheck: { kind: "refused" },
    },
    "duplicate-check-away": {
      ...base,
      description: "The duplicate check of the add dialog finds the engine away: no alert shows, and nothing is asked until the engine returns.",
      duplicateCheck: { kind: "away" },
    },
  } satisfies Record<string, Scenario>;
}
