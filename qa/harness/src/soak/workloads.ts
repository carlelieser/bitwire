import { clickDownload } from "../app/screens.ts";
import { press, typeText, withText } from "../app/ui.ts";
import type { JobView } from "../guest/engine.ts";
import type { ScenarioContext } from "../run/context.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog, clickConfirmButton, clickToastAction, openAndType, readConfirm, setConfirmCheck, waitForSteadyDialog, waitForToast } from "../scenarios/steps/dialogs.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import { expectedDigest, fixtureUrl } from "../scenarios/steps/files.ts";
import { engineOf, rowFor } from "../scenarios/steps/jobs.ts";

/** How the session ends after its workload (qa/soak.md §3). */
export type QuitMode = "quit" | "stop" | "idle";

/** What a workload started: each job by its unique input URL, and whether the session must end by stopping. */
export type WorkloadOutcome = { inputs: string[]; quit?: QuitMode };

export type Workload = { id: string; run(context: ScenarioContext, session: number): Promise<WorkloadOutcome> };

const LARGE_BOUND_MS = 150_000;

/** A fixture URL unique to the session, so a link is never a duplicate of an earlier session's (the server ignores the query). */
export function sessionUrl(id: string, session: number): string {
  return `${fixtureUrl(id)}?soak=${session}`;
}

export function waitForInput(context: ScenarioContext, input: string, until: { state: string; boundMs: number }): Promise<JobView> {
  return waitFor(`${input}: ${until.state}`, until.boundMs, async () => {
    const job = (await engineOf(context).jobs()).find((candidate) => candidate.input === input);
    return job?.state === until.state ? job : undefined;
  });
}

function waitForFraction(context: ScenarioContext, input: string, fraction: number): Promise<JobView> {
  return waitFor(`${input}: past ${fraction * 100} %`, 30_000, async () => {
    const job = (await engineOf(context).jobs()).find((candidate) => candidate.input === input);
    return job?.totalBytes && job.completedBytes > fraction * job.totalBytes ? job : undefined;
  });
}

async function addAndComplete(context: ScenarioContext, ids: string[], session: number, extra: string[] = []): Promise<WorkloadOutcome> {
  const inputs = ids.map((id) => sessionUrl(id, session));
  await addThroughDialog(context, [...inputs, ...extra], `s${session}`);
  for (const input of inputs) await waitForInput(context, input, { state: "complete", boundMs: LARGE_BOUND_MS });
  return { inputs };
}

/** Selects the job's row with a click and presses keys on the real keyboard. */
async function keysOnRow(context: ScenarioContext, job: JobView, keys: Parameters<typeof press>[1]): Promise<void> {
  await rowFor(await context.launchedApp(), job.name).click();
  await press(context.hypervisor, keys);
}

async function pauseAndResume(context: ScenarioContext, session: number): Promise<WorkloadOutcome> {
  const input = sessionUrl("FX-LARGE", session);
  await addThroughDialog(context, [input], `s${session}`);
  const job = await waitForFraction(context, input, 0.2);
  await keysOnRow(context, job, ["spc"]);
  await waitForInput(context, input, { state: "paused", boundMs: 5_000 });
  await keysOnRow(context, job, ["spc"]);
  await waitForInput(context, input, { state: "complete", boundMs: LARGE_BOUND_MS });
  return { inputs: [input] };
}

async function busyServer(context: ScenarioContext, session: number): Promise<WorkloadOutcome> {
  const input = sessionUrl("FX-503", session);
  await openAndType(context, [input]);
  context.fixtures.armBusy();
  await waitForSteadyDialog(await context.launchedApp(), 5_000);
  await clickDownload(await context.launchedApp(), 5_000);
  await waitForInput(context, input, { state: "complete", boundMs: 90_000 });
  return { inputs: [input] };
}

async function withChecksum(context: ScenarioContext, session: number, kind: "typed" | "published"): Promise<WorkloadOutcome> {
  const fixture = kind === "typed" ? "FX-SMALL" : "FX-SIDECAR";
  const input = sessionUrl(fixture, session);
  await openAndType(context, [input]);
  const app = await context.launchedApp();
  if (kind === "typed") {
    await app.browser.$(".checksum-input").click();
    await typeText(context.hypervisor, `sha256:${expectedDigest(fixtureById("FX-SMALL"))}`);
  } else {
    const offer = await waitFor("Use published checksum offered", 5_000, async () => {
      const button = await withText(await app.browser.$('[role="alertdialog"]'), "Use published checksum");
      return (await button.isExisting()) ? button : undefined;
    });
    await offer.click();
  }
  await waitForSteadyDialog(app, 5_000);
  await clickDownload(app, 5_000);
  await waitForInput(context, input, { state: "complete", boundMs: 60_000 });
  return { inputs: [input] };
}

async function removeAndUndo(context: ScenarioContext, session: number): Promise<WorkloadOutcome> {
  const { inputs } = await addAndComplete(context, ["FX-SMALL"], session);
  await removeWithUndo(context, await waitForInput(context, inputs[0] ?? "", { state: "complete", boundMs: 1_000 }));
  return { inputs };
}

/** Removes a finished job, takes it back with Undo, then removes it again with its file to the Trash (QA-REM-01/02). */
export async function removeWithUndo(context: ScenarioContext, job: JobView): Promise<void> {
  const browser = (await context.launchedApp()).browser;
  await keysOnRow(context, job, ["delete"]);
  await readConfirm(browser, 2_000);
  await clickConfirmButton(browser, "Remove");
  await waitForToast(browser, 2_000);
  await clickToastAction(browser, "Undo");
  await waitForInput(context, job.input, { state: "complete", boundMs: 5_000 });
  await keysOnRow(context, job, ["delete"]);
  await readConfirm(browser, 2_000);
  await setConfirmCheck(browser, "Move the file to the Trash", true);
  await clickConfirmButton(browser, "Remove");
  await waitFor("removed to the Trash", 5_000, async () => ((await engineOf(context).jobs()).some((j) => j.id === job.id) ? undefined : true));
}

async function cancelLarge(context: ScenarioContext, session: number): Promise<WorkloadOutcome> {
  const input = sessionUrl("FX-LARGE", session);
  await addThroughDialog(context, [input], `s${session}`);
  const job = await waitForFraction(context, input, 0.1);
  await keysOnRow(context, job, ["delete"]);
  const browser = (await context.launchedApp()).browser;
  await readConfirm(browser, 2_000);
  await clickConfirmButton(browser, "Cancel download");
  await waitFor("cancelled", 5_000, async () => ((await engineOf(context).jobs()).some((j) => j.id === job.id) ? undefined : true));
  return { inputs: [] };
}

async function stopMidway(context: ScenarioContext, session: number): Promise<WorkloadOutcome> {
  const input = sessionUrl("FX-LARGE", session);
  await addThroughDialog(context, [input], `s${session}`);
  await waitForFraction(context, input, 0.2);
  return { inputs: [input], quit: "stop" };
}

/** The rotation of qa/soak.md §3, W1 to W10; every job in it is expected to complete (or, W9, to be cancelled). */
export const WORKLOADS: readonly Workload[] = [
  { id: "W1", run: (c, n) => addAndComplete(c, ["FX-SMALL"], n) },
  { id: "W2", run: (c, n) => addAndComplete(c, ["FX-SMALL", "FX-CD", "FX-SIDECAR"], n, [sessionUrl("FX-404", n)]) },
  { id: "W3", run: pauseAndResume },
  { id: "W4", run: busyServer },
  { id: "W5", run: (c, n) => withChecksum(c, n, "typed") },
  { id: "W6", run: (c, n) => withChecksum(c, n, "published") },
  { id: "W7", run: (c, n) => addAndComplete(c, ["FX-CD"], n) },
  { id: "W8", run: removeAndUndo },
  { id: "W9", run: cancelLarge },
  { id: "W10", run: stopMidway },
];

/** Resumes the job a W10 session left paused: select its row, `Space`, wait for Completed (soak.md §3). */
export async function resumeLeftPaused(context: ScenarioContext, input: string): Promise<void> {
  const job = await waitForInput(context, input, { state: "paused", boundMs: 10_000 });
  await keysOnRow(context, job, ["spc"]);
  await waitForInput(context, input, { state: "complete", boundMs: LARGE_BOUND_MS });
}
