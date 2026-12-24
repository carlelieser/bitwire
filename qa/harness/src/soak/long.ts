import { appendFile, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { waitForMainWindow } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import type { ScenarioContext } from "../run/context.ts";
import { STOP_BOUND_MS, type RunSetup } from "../run/runner.ts";
import { addThroughDialog } from "../scenarios/steps/dialogs.ts";
import { engineOf, rowFor } from "../scenarios/steps/jobs.ts";
import { guestSeconds, isAlive, readPids, sampleProcesses, type Pids } from "./probe.ts";
import { emptyFinishedFiles, openSoakContext } from "./run.ts";
import { checkingStart, quit, type Carry, type SessionRecord } from "./session.ts";
import { renderSummary, type Tier } from "./summary.ts";
import { removeWithUndo, sessionUrl, waitForInput } from "./workloads.ts";
import { waitFor } from "../run/wait.ts";

const MINUTE = 60_000;
const BATCH = ["FX-LARGE", "FX-SMALL", "FX-SMALL", "FX-SMALL", "FX-CD", "FX-SIDECAR"];
const ANSWER_BOUND_MS = 2_000;
const OUTAGE_MS = 60_000;
/** Long-session inputs carry `?soak=L<batch>-<n>`, apart from the short sessions' `?soak=<n>`. */
const MARKER = "?soak=L";

type Plan = { hours: number; startedAt: number };

/** The batch's links, each unique to the batch so none is a duplicate; the large file first. */
function batchLinks(batch: number): string[] {
  return BATCH.map((id, index) => sessionUrl(id, 0).replace("?soak=0", `${MARKER}${batch}-${index}`));
}

async function addBatch(context: ScenarioContext, batch: number): Promise<void> {
  await addThroughDialog(context, batchLinks(batch), `batch-${batch}`);
}

/** Pauses and resumes the large download just added with `Space`, as QA-CTL-01 does, each state change awaited. */
async function pauseAndResumeOne(context: ScenarioContext, batch: number): Promise<string> {
  const input = batchLinks(batch)[0] ?? "";
  const running = await waitFor(`${input} past 10 %`, 60_000, async () => {
    const job = (await engineOf(context).jobs()).find((candidate) => candidate.input === input);
    return job?.state === "active" && job.totalBytes && job.completedBytes > job.totalBytes / 10 ? job : undefined;
  });
  await rowFor(await context.launchedApp(), running.name).click();
  await press(context.hypervisor, ["spc"]);
  await waitForInput(context, input, { state: "paused", boundMs: 5_000 });
  await press(context.hypervisor, ["spc"]);
  await waitFor(`${input} running again`, 10_000, async () => {
    const job = (await engineOf(context).jobs()).find((candidate) => candidate.input === input);
    return job && job.state !== "paused" ? job : undefined;
  });
  return `paused and resumed ${running.id}`;
}

async function cutLink(context: ScenarioContext): Promise<string> {
  await context.hypervisor.setLink(false);
  await new Promise((resolve) => setTimeout(resolve, OUTAGE_MS));
  await context.hypervisor.setLink(true);
  return `link down for ${OUTAGE_MS / 1000} s`;
}

/** One sample (QA-SOAK-02 step 2): processes, job counts by state, and how long the window took to answer. */
async function sample(context: ScenarioContext, pids: Pids) {
  const started = Date.now();
  const app = await context.launchedApp();
  const isAnswered = await app.browser.execute(() => document.readyState).then(() => true, () => false);
  const answerMs = Date.now() - started;
  const states: Record<string, number> = {};
  for (const job of await engineOf(context).jobs()) states[job.state] = (states[job.state] ?? 0) + 1;
  const alive = { ui: await isAlive(context.guest, pids.ui), engine: (await readPids(context.guest)).engine === pids.engine };
  return { at: new Date().toISOString(), ...(await sampleProcesses(context.guest, pids)), states, answerMs, isAnswered, alive };
}

/** What is due at a minute of the run (qa/soak.md §4), scaled to the run's length when it is under 24 hours. */
function dueAt(minute: number, plan: Plan): string[] {
  const due: string[] = [];
  if (minute % 10 === 0) due.push("batch");
  if (minute % 60 === 30) due.push("pause");
  if (minute === Math.round((plan.hours * 60) / 2)) due.push("outage");
  if (minute % 60 === 0 && minute > 0) due.push("housekeeping");
  if (minute % 360 === 180) due.push("remove");
  return due;
}

async function runDue(context: ScenarioContext, task: string, batch: number): Promise<string> {
  if (task === "batch") return addBatch(context, batch).then(() => `added batch ${batch}`);
  if (task === "pause") return pauseAndResumeOne(context, batch);
  if (task === "outage") return cutLink(context);
  if (task === "remove") return removeOne(context);
  return emptyFinishedFiles(context);
}

async function removeOne(context: ScenarioContext): Promise<string> {
  const finished = (await engineOf(context).jobs()).find((job) => job.state === "complete" && job.input.includes(MARKER));
  if (!finished) return "no finished download to remove";
  await removeWithUndo(context, finished);
  return `removed ${finished.id}, undid it, removed it to the Trash`;
}

/** The minute loop: a sample every 5 minutes, taken before that minute's tasks (so a link cut is not timed as the window), then the due tasks; a task that fails is a hang, recorded with its minute. */
async function keepLoaded(context: ScenarioContext, plan: Plan, out: { log: string; pids: Pids }): Promise<string[]> {
  const hangs: string[] = [];
  let batch = 0;
  for (let minute = 0; minute < plan.hours * 60; minute += 1) {
    const tick = Date.now();
    if (minute % 5 === 0) {
      const taken = await sample(context, out.pids);
      if (!taken.isAnswered || taken.answerMs > ANSWER_BOUND_MS) hangs.push(`minute ${minute}: the window answered in ${taken.answerMs} ms`);
      await appendFile(out.log, `${JSON.stringify({ minute, sample: taken })}\n`);
    }
    for (const task of dueAt(minute, plan)) {
      const done = await runDue(context, task, (batch += task === "batch" ? 1 : 0)).catch((error: Error) => {
        hangs.push(`minute ${minute}, ${task}: ${error.message}`);
        return `failed: ${error.message}`;
      });
      await appendFile(out.log, `${JSON.stringify({ minute, task, done })}\n`);
    }
    await new Promise((resolve) => setTimeout(resolve, Math.max(0, MINUTE - (Date.now() - tick))));
  }
  return hangs;
}

/** Counts the long session's own jobs: those that reached Completed over all it added (soak.md §5). */
async function countJobs(context: ScenarioContext): Promise<{ started: number; completed: number }> {
  const own = (await engineOf(context).jobs()).filter((job) => job.input.includes(MARKER));
  return { started: own.length, completed: own.filter((job) => job.state === "complete").length };
}

/** QA-SOAK-02: one app session kept under load for the given hours, then quit and checked at the next start. */
export async function runLongSoak(setup: RunSetup, options: { hours: number; tier: Tier }): Promise<string> {
  const { context, apps } = await openSoakContext(setup, "QA-SOAK-02");
  const log = join(context.evidence.dir, "samples.jsonl");
  const record: SessionRecord = { number: 1, workload: "steady load", quit: "stop", jobsStarted: 0, jobsCompleted: 0, crashRecords: [] };
  try {
    const startedAt = await guestSeconds(context.guest);
    await waitForMainWindow(await context.launchedApp(), 30_000);
    const pids = await readPids(context.guest);
    const hangs = await keepLoaded(context, { hours: options.hours, startedAt }, { log, pids });
    const counts = await countJobs(context);
    Object.assign(record, { jobsStarted: counts.started, jobsCompleted: counts.completed, hang: hangs.join("\n") || undefined });
    record.finding = (await readPids(context.guest)).engine === pids.engine && (await isAlive(context.guest, pids.ui)) ? undefined : "a Bitwire process ended during the session";
    const carry: Carry = { previous: { number: 1, startedAt, engine: pids.engine, isEngineStopped: false } };
    record.laterFinding = await endAndRestart(context, carry, pids);
  } finally {
    await apps.close().catch(() => undefined);
    const summary = renderSummary({ title: `QA-SOAK-02: one ${options.hours}-hour session`, tier: options.tier, note: LONG_NOTE }, [record]);
    await writeFile(join(context.evidence.dir, "summary.md"), summary);
    await setup.hypervisor.stop(STOP_BOUND_MS);
  }
  return readFile(join(context.evidence.dir, "summary.md"), "utf8");
}

/** Quits (Stop downloads and quit while a job is active), then starts again and checks for `interrupted` (step 3). */
async function endAndRestart(context: ScenarioContext, carry: Carry, pids: Pids): Promise<string | undefined> {
  const isEngineStopped = await quit(context, "stop", pids);
  carry.previous = carry.previous && { ...carry.previous, isEngineStopped };
  return checkingStart(context, carry);
}

const LONG_NOTE = "Memory and open-file samples are in samples.jsonl; they are reported, not scored (no documented target).";
