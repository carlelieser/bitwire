// Changes whose connection closes before the engine answers (P-122): every
// change, a welcome step's write, and an action on more downloads than one
// engine call takes (ARCHITECTURE §9.2), which says the runs never sent and
// the run lost after others were answered.

import { MAX_COMMAND_IDS } from "../jobs/chunked";
import { listOf } from "./manyJobs";
import type { Scenario } from "./scenario";

/** One more than a call takes, so an action on all of them goes in two runs. */
const TWO_RUNS = MAX_COMMAND_IDS + 1;
const DROPS = { kind: "drops", afterMs: 30_000, recoversOn: 1, holdsChanges: true } as const;

/** The scenarios built on `everything`, a scenario with everything in it, and `firstRun`, one that starts with the welcome flow. */
export function unknownOutcomeScenarios(everything: Scenario, firstRun: Scenario) {
  const jobs = (now: number) => listOf(TWO_RUNS, now);
  return {
    "welcome-unknown-outcome": { ...firstRun, description: "First run, and the welcome flow's write waits unanswered until the connection drops 30 s in (or `bitwirePreview.transport.drop()`), then is lost with it: the step says its choices may or may not have been saved.", connection: DROPS },
    "unknown-outcome": { ...everything, description: "Every change sent to the engine (an add, a job action, a setting) waits unanswered until the connection drops 30 s in, then is lost with it, so the windows say it may or may not have been done; the engine answers the first reconnect.", connection: DROPS },
    "unknown-never-sent": {
      ...everything,
      description: `${TWO_RUNS.toLocaleString()} downloads, and every change waits unanswered until the connection drops 30 s in (or \`bitwirePreview.transport.drop()\`). Select all (Cmd or Ctrl+A) and pause: the first run is lost, so the warning toast names the downloads that may or may not have been paused and the one the second run never sent.`,
      jobs,
      connection: DROPS,
    },
    "unknown-chunked": {
      ...everything,
      description: `${TWO_RUNS.toLocaleString()} downloads, and the engine answers the first change, then holds the next unanswered until the connection drops 30 s in (or \`bitwirePreview.transport.drop()\`). Select all (Cmd or Ctrl+A) and pause: the first run is done and the second is lost, so the warning toast names the download that may or may not have been paused.`,
      jobs,
      connection: { ...DROPS, answersFirst: 1 },
    },
  } satisfies Record<string, Scenario>;
}
