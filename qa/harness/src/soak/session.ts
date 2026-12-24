import { waitForMainWindow } from "../app/screens.ts";
import { activateTrayItem, trayMenuItems } from "../app/tray.ts";
import type { ScenarioContext } from "../run/context.ts";
import { engineOf } from "../scenarios/steps/jobs.ts";
import { crashRecordsSince, guestSeconds, interruptedSince, isAlive, type Pids, readPids, waitForExit } from "./probe.ts";
import { type QuitMode, resumeLeftPaused, WORKLOADS } from "./workloads.ts";

const START_BOUND_MS = 30_000;
const QUIT_BOUND_MS = 15_000;
/** `engine.idle_exit` for the soak: the key's lowest accepted value (a duration from 1 min). */
export const SOAK_IDLE_EXIT = "1m";
const IDLE_BOUND_MS = 90_000;

/** What carries from one session to the next (qa/soak.md §2, §3). */
export type Carry = {
  previous?: { number: number; startedAt: number; engine: string; isEngineStopped: boolean };
  pausedInput?: string;
};

/** One session's findings; `finding` names what made it not crash-free, `hang` what broke it otherwise. */
export type SessionRecord = {
  number: number;
  workload: string;
  quit: QuitMode;
  jobsStarted: number;
  jobsCompleted: number;
  finding?: string;
  hang?: string;
  /** Set at the next start: the previous session's engine ended unasked, or `interrupted` was logged. */
  laterFinding?: string;
  crashRecords: string[];
  /** The screen and window captured when the workload broke. */
  hangEvidence?: string[];
};

/** Checks the previous session at this start: its engine still the same unless asked to stop, and no `interrupted`. */
async function checkPrevious(context: ScenarioContext, carry: Carry, pids: Pids): Promise<string | undefined> {
  const previous = carry.previous;
  if (!previous) return undefined;
  const findings: string[] = [];
  if (!previous.isEngineStopped && pids.engine !== previous.engine) findings.push(`engine ${previous.engine} ended unasked (now ${pids.engine})`);
  const interrupted = await interruptedSince(engineOf(context), { seconds: previous.startedAt, marker: `?soak=${previous.number}` });
  if (interrupted.length > 0) findings.push(`interrupted at this start: ${interrupted.join("; ")}`);
  return findings.length > 0 ? findings.join("\n") : undefined;
}

/** Quits the way the rotation says; returns whether the engine was asked to stop, or throws at a bound. */
export async function quit(context: ScenarioContext, mode: QuitMode, pids: Pids): Promise<boolean> {
  const labels = (await trayMenuItems(context.guest)).map((item) => item.label);
  const isStopOffered = labels.includes("Stop downloads and quit");
  const isStop = mode === "stop" && isStopOffered;
  await activateTrayItem(context.guest, isStop ? "Stop downloads and quit" : "Quit Bitwire");
  const waited = isStop ? [pids.ui, pids.engine] : [pids.ui];
  if (!(await waitForExit(context.guest, waited, QUIT_BOUND_MS))) throw new Error(`quit (${mode}): still running after ${QUIT_BOUND_MS} ms`);
  await context.closeApp();
  if (mode !== "idle") return isStop;
  if (!(await waitForExit(context.guest, [pids.engine], IDLE_BOUND_MS))) throw new Error(`engine still running ${IDLE_BOUND_MS} ms after Quit Bitwire`);
  return true;
}

/** A start that only checks the previous session (its next start, for the last session of a soak), then quits. */
export async function checkingStart(context: ScenarioContext, carry: Carry): Promise<string | undefined> {
  await waitForMainWindow(await context.launchedApp(), START_BOUND_MS);
  const pids = await readPids(context.guest);
  const finding = await checkPrevious(context, carry, pids);
  await quit(context, "stop", pids);
  return finding;
}

function quitModeFor(number: number, requested?: QuitMode): QuitMode {
  if (requested) return requested;
  return number % 50 === 25 ? "idle" : "quit";
}

/** Runs session n: start, the previous session's checks, the workload, the process check, the quit (QA-SOAK-01). */
export async function runSession(context: ScenarioContext, number: number, carry: Carry): Promise<SessionRecord> {
  const workload = WORKLOADS[(number - 1) % WORKLOADS.length];
  if (!workload) throw new Error("no workloads");
  const record: SessionRecord = { number, workload: workload.id, quit: "quit", jobsStarted: 0, jobsCompleted: 0, crashRecords: [] };
  const startedAt = await guestSeconds(context.guest);
  await waitForMainWindow(await context.launchedApp(), START_BOUND_MS);
  const pids = await readPids(context.guest);
  record.laterFinding = await checkPrevious(context, carry, pids);
  const outcome = await runWorkload(context, { number, workload, carry }, record);
  record.quit = quitModeFor(number, outcome?.quit);
  record.finding = await processFinding(context, pids);
  const isEngineStopped = await quit(context, record.quit, pids).catch((error: Error) => {
    record.hang = [record.hang, error.message].filter(Boolean).join("\n");
    return false;
  });
  record.crashRecords = await crashRecordsSince(context.guest, startedAt);
  carry.previous = { number, startedAt, engine: pids.engine, isEngineStopped };
  carry.pausedInput = record.quit === "stop" ? outcome?.inputs[0] : undefined;
  return record;
}

async function runWorkload(context: ScenarioContext, run: { number: number; workload: (typeof WORKLOADS)[number]; carry: Carry }, record: SessionRecord) {
  const carried = run.carry.pausedInput ? 1 : 0;
  try {
    if (run.carry.pausedInput) await resumeLeftPaused(context, run.carry.pausedInput);
    const outcome = await run.workload.run(context, run.number);
    const owned = outcome.quit === "stop" ? 0 : outcome.inputs.length;
    record.jobsStarted = owned + carried;
    record.jobsCompleted = owned + carried;
    return outcome;
  } catch (error) {
    record.hang = `workload ${run.workload.id}: ${(error as Error).message}`;
    const app = await context.launchedApp();
    record.hangEvidence = await context.evidence.step(`s${run.number}-hang`, app).catch((failure: Error) => [`no capture: ${failure.message}`]);
    const own = (await engineOf(context).jobs()).filter((job) => job.input.endsWith(`?soak=${run.number}`));
    record.jobsStarted = own.length + carried;
    record.jobsCompleted = own.filter((job) => job.state === "complete").length;
    return undefined;
  }
}

/** Both processes alive and the engine's pid unchanged (soak.md §2). */
async function processFinding(context: ScenarioContext, pids: Pids): Promise<string | undefined> {
  const now = await readPids(context.guest);
  const findings: string[] = [];
  if (!(await isAlive(context.guest, pids.ui))) findings.push(`bitwire-desktop ${pids.ui} ended before the quit`);
  if (now.engine !== pids.engine) findings.push(`bitwired ${pids.engine} ended before the quit (now ${now.engine || "none"})`);
  return findings.length > 0 ? findings.join("\n") : undefined;
}
