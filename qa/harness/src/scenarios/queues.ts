// QA-QUE-01: a new queue, a queue's downloads at once, pausing a queue, and deleting one (FEATURES §F-3.1, §5 Sidebar).

import { clickDownload } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import type { JobView, QueueView } from "../guest/engine.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import { waitFor } from "../run/wait.ts";
import { QUE } from "./queueSpecs.ts";
import { clickConfirmButton, describeConfirm, machineOf, openAndType, readConfirm, waitForGone, waitForSteadyDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { engineOf, UI_BOUND_MS } from "./steps/jobs.ts";
import { CONCURRENCY_FIELD, chooseFromMenu, describeJobs, menuLabels, queueItem, queueSheet, rowIds, sheetWhen, sidebarQueues, typeOverField } from "./steps/queues.ts";

const LINKS = [1, 2, 3, 4, 5].map((n) => `${fixtureUrl("FX-LARGE")}?q=${n}`);
const SAMPLE_MS = 15_000;
const QUIET_MS = 5_000;

const ours = async (context: ScenarioContext): Promise<JobView[]> => (await engineOf(context).jobs()).filter((job) => LINKS.includes(job.input));
const queueNamed = async (context: ScenarioContext, name: string): Promise<QueueView | undefined> => (await engineOf(context).queues()).find((queue) => queue.name === name);
const isRunning = (job: JobView | undefined) => job?.state === "active";

/** Waits until the five jobs satisfy the test; returns them either way. */
function jobsWhen(context: ScenarioContext, label: string, test: (jobs: JobView[]) => boolean, boundMs = UI_BOUND_MS): Promise<JobView[]> {
  return waitFor(label, boundMs, async () => {
    const jobs = await ours(context);
    return test(jobs) ? jobs : undefined;
  }).catch(() => ours(context));
}

/** Reads the five jobs for a while; returns the most that ran at once and every reading. */
async function watchRunning(context: ScenarioContext, forMs: number): Promise<{ most: number; readings: string[] }> {
  const readings: string[] = [];
  let most = 0;
  for (const until = Date.now() + forMs; Date.now() < until; ) {
    const running = (await ours(context)).filter(isRunning).length;
    most = Math.max(most, running);
    readings.push(`${new Date().toISOString().slice(11, 23)} ${running} active`);
  }
  return { most, readings };
}

async function stepNewQueue(context: ScenarioContext): Promise<void> {
  const machine = await machineOf(context);
  const { app } = machine;
  await app.browser.$(".sidebar .sidebar-add").click();
  const fresh = await sheetWhen(app, (sheet) => sheet.title !== "");
  const freshShots = await context.evidence.step("step1-new-queue", app);
  context.record.verify(QUE.fresh, { isMet: fresh.title === "New queue" && fresh.concurrency === "3" && fresh.text.includes("No limit"), observed: JSON.stringify(fresh, null, 1), evidence: freshShots });
  await typeOverField(machine, "#queue-name", "   ");
  const blank = await sheetWhen(app, (sheet) => sheet.nameMessage !== "");
  await typeOverField(machine, "#queue-name", "default");
  const taken = await sheetWhen(app, (sheet) => sheet.nameMessage.includes("already"));
  const refusedShots = await context.evidence.step("step1-refused", app);
  const isBlank = blank.nameMessage === "Enter a name." && !blank.isSaveEnabled && !taken.isSaveEnabled;
  const observed = `spaces: ${JSON.stringify(blank.nameMessage)}, Save enabled ${blank.isSaveEnabled}\ndefault: ${JSON.stringify(taken.nameMessage)}, Save enabled ${taken.isSaveEnabled}`;
  context.record.verify(QUE.refused, { isMet: isBlank && taken.nameMessage === "A queue named Default already exists.", observed, evidence: refusedShots });
  await typeOverField(machine, "#queue-name", "  Two  ");
  await typeOverField(machine, CONCURRENCY_FIELD, "2");
  await press(machine.hypervisor, ["ret"]);
  const isClosed = await waitForGone(app.browser, ".bw-sheet", UI_BOUND_MS).catch(() => false);
  const two = await waitFor("queue Two in the engine", UI_BOUND_MS, () => queueNamed(context, "Two")).catch(() => undefined);
  const side = await sidebarQueues(app);
  const shots = await context.evidence.step("step1-created", app);
  const names = side.items.map((item) => item.name).join(", ");
  context.record.verify(QUE.created, { isMet: isClosed === true && names === "Default, Two" && two?.maxActive === 2, observed: `sheet closed: ${isClosed}; sidebar: ${names}; engine: ${JSON.stringify(two)}`, evidence: shots });
  context.record.verify(QUE.focusPlus, { isMet: side.focused === "New queue", observed: `focus: ${side.focused}`, evidence: shots });
}

async function stepEditDefault(context: ScenarioContext): Promise<void> {
  const machine = await machineOf(context);
  const { app } = machine;
  await chooseFromMenu(context, await queueItem(app, "Default"), ["Edit…"]);
  const sheet = await sheetWhen(app, (shown) => shown.title !== "");
  await typeOverField(machine, CONCURRENCY_FIELD, "2");
  await press(machine.hypervisor, ["ret"]);
  await waitForGone(app.browser, ".bw-sheet", UI_BOUND_MS).catch(() => false);
  const fallback = await queueSheet(app);
  const saved = await waitFor("Default runs 2 at once", UI_BOUND_MS, async () => ((await queueNamed(context, "Default"))?.maxActive === 2 ? queueNamed(context, "Default") : undefined)).catch(() => queueNamed(context, "Default"));
  const shots = await context.evidence.step("step2-edited", app);
  const isEdited = sheet.title === "Edit queue" && sheet.name === "Default" && sheet.concurrency === "3" && saved?.maxActive === 2;
  context.record.verify(QUE.edited, { isMet: isEdited, observed: `sheet as opened: ${JSON.stringify(sheet)}\nafter Enter: ${fallback.title || "(closed)"}\nengine: ${JSON.stringify(saved)}`, evidence: shots });
}

async function stepFive(context: ScenarioContext): Promise<string[]> {
  const app = await context.launchedApp();
  await openAndType(context, LINKS);
  await waitForSteadyDialog(app, 10_000);
  await clickDownload(app, 5_000);
  await waitForGone(app.browser, "#add-inputs", 5_000);
  await (await queueItem(app, "Default")).click();
  await jobsWhen(context, "two running", (jobs) => jobs.length === 5 && jobs.filter(isRunning).length >= 2, 20_000);
  const watched = await watchRunning(context, SAMPLE_MS);
  const order = await rowIds(app);
  const jobs = await ours(context);
  const shots = await context.evidence.step("step3-five", app);
  const running = jobs.filter(isRunning).map((job) => job.id).sort();
  const isFirstTwo = running.join() === order.slice(0, 2).sort().join();
  const observed = `most active at once: ${watched.most} over ${watched.readings.length} readings\nlist order: ${order.map((id) => jobs.find((job) => job.id === id)?.input.split("?")[1] ?? id).join(", ")}\n${describeJobs(jobs)}`;
  context.record.verify(QUE.atMost, { isMet: watched.most <= 2 && running.length === 2 && isFirstTwo, observed, evidence: shots });
  return order;
}

async function stepOrder(context: ScenarioContext, order: string[]): Promise<void> {
  const app = await context.launchedApp();
  await app.browser.$(`#job-${order[0]}`).click();
  await press(context.hypervisor, ["spc"]);
  const byId = (jobs: JobView[], index: number) => jobs.find((job) => job.id === order[index]);
  const jobs = await jobsWhen(context, "the third starts", (shown) => byId(shown, 0)?.state === "paused" && isRunning(byId(shown, 2)), 10_000);
  const shots = await context.evidence.step("step4-third", app);
  const isOrdered = byId(jobs, 0)?.state === "paused" && isRunning(byId(jobs, 1)) && isRunning(byId(jobs, 2)) && !isRunning(byId(jobs, 3)) && !isRunning(byId(jobs, 4));
  context.record.verify(QUE.inOrder, { isMet: isOrdered, observed: order.map((id, index) => `${index + 1}. ${describeJobs(jobs.filter((job) => job.id === id))}`).join("\n"), evidence: shots });
}

async function stepPauseResume(context: ScenarioContext, order: string[]): Promise<boolean> {
  const app = await context.launchedApp();
  await chooseFromMenu(context, await queueItem(app, "Default"), ["Pause"]);
  const paused = await jobsWhen(context, "all five paused", (jobs) => jobs.every((job) => job.state === "paused"));
  const quiet = await watchRunning(context, QUIET_MS);
  const labels = await menuLabels(context, await queueItem(app, "Default"));
  const shots = await context.evidence.step("step5-paused", app);
  const isPaused = paused.every((job) => job.state === "paused") && quiet.most === 0 && labels.includes("Resume") && !labels.includes("Pause");
  context.record.verify(QUE.paused, { isMet: isPaused, observed: `${describeJobs(paused)}\nmost active in the next ${QUIET_MS / 1000} s: ${quiet.most}\nmenu: ${labels.join(", ")}`, evidence: shots });
  context.record.notBuilt(QUE.pausedLook, { observed: "FEATURES says the paused look is not built yet; see the picture", evidence: shots });
  await chooseFromMenu(context, await queueItem(app, "Default"), ["Resume"]);
  const isBack = (jobs: JobView[]) => jobs.every((job) => (job.id === order[0] ? job.state === "paused" : job.state !== "paused"));
  const resumed = await jobsWhen(context, "the queue's pause undone", isBack);
  const resumedShots = await context.evidence.step("step5-resumed", app);
  context.record.verify(QUE.resumed, { isMet: isBack(resumed), observed: describeJobs(resumed), evidence: resumedShots });
  return isPaused && isBack(resumed);
}

async function stepMoveAndDelete(context: ScenarioContext, order: string[]): Promise<boolean> {
  const app = await context.launchedApp();
  const two = await queueNamed(context, "Two");
  await chooseFromMenu(context, await app.browser.$(`#job-${order[4]}`), ["Move to queue", "Two"]);
  const moved = await jobsWhen(context, "the fifth in Two", (jobs) => jobs.find((job) => job.id === order[4])?.["queue"] === two?.id);
  const movedShots = await context.evidence.step("step6-moved", app);
  const fifth = () => moved.find((job) => job.id === order[4]);
  context.record.verify(QUE.moved, { isMet: Boolean(two) && fifth()?.["queue"] === two?.id, observed: `Two: ${two?.id}\n${describeJobs(moved)}`, evidence: movedShots });
  await chooseFromMenu(context, await queueItem(app, "Two"), ["Delete…"]);
  const question = await readConfirm(app.browser, UI_BOUND_MS);
  const askedShots = await context.evidence.step("step6-asked", app);
  const isAsked = question.title === "Delete the queue Two?" && question.body === "Its 1 download moves to the Default queue." && question.buttons.join("|") === "Keep|Delete queue";
  context.record.verify(QUE.asked, { isMet: isAsked, observed: describeConfirm(question), evidence: askedShots });
  await clickConfirmButton(app.browser, "Delete queue");
  const isGone = await waitFor("Two removed", UI_BOUND_MS, async () => ((await queueNamed(context, "Two")) ? undefined : true)).catch(() => false);
  const side = await sidebarQueues(app);
  const fallback = await queueNamed(context, "Default");
  const after = await jobsWhen(context, "the fifth in Default", (jobs) => jobs.find((job) => job.id === order[4])?.["queue"] === fallback?.id);
  const labels = await menuLabels(context, await queueItem(app, "Default"));
  const shots = await context.evidence.step("step6-deleted", app);
  const isDeleted = isGone === true && side.items.every((item) => item.name !== "Two") && after.find((job) => job.id === order[4])?.["queue"] === fallback?.id && !labels.includes("Delete…");
  context.record.verify(QUE.deleted, { isMet: isDeleted, observed: `engine still has Two: ${isGone !== true}; sidebar: ${side.items.map((item) => item.name).join(", ")}\n${describeJobs(after)}\nDefault's menu: ${labels.join(", ")}`, evidence: shots });
  context.record.verify(QUE.focusDefault, { isMet: side.focused === "Default", observed: `focus: ${side.focused}`, evidence: shots });
  return isDeleted;
}

async function runQue01(context: ScenarioContext): Promise<boolean> {
  await stepNewQueue(context);
  await stepEditDefault(context);
  const order = await stepFive(context);
  await stepOrder(context, order);
  const isPaused = await stepPauseResume(context, order);
  const isDeleted = await stepMoveAndDelete(context, order);
  return isPaused && isDeleted;
}

export const QUEUE_SCENARIOS: Scenario[] = [{ id: "QA-QUE-01", title: "A new queue, a queue's downloads at once, pausing a queue, and deleting one", checks: Object.values(QUE), run: runQue01 }];
