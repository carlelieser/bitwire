import { press } from "../app/ui.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import { guestSha256 } from "../guest/files.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import {
  addThroughDialog,
  clickConfirmButton,
  clickToastAction,
  type ConfirmDialog,
  describeConfirm,
  readConfirm,
  setConfirmCheck,
  waitForGone,
  waitForToast,
} from "./steps/dialogs.ts";
import { downloadedFile, expectedDigest, fixtureUrl, partFiles } from "./steps/files.ts";
import { engineOf, rowFor, waitForJob, waitForProgress, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({
  id,
  docRefs,
  expected,
  severityIfFail,
});
const CONFIRM = "FEATURES §F-5.1 Confirmation dialogs";
const SAFE = `${CONFIRM}: "The safe button is the default and answers \`Enter\` and \`Esc\`"`;
const SMALL_DIGEST = expectedDigest(fixtureById("FX-SMALL"));
const TRASHED = "~/.local/share/Trash/files/small.bin";

/** Adds FX-SMALL, waits for it to complete, selects its row and presses Delete on the real keyboard. */
async function completeAndDelete(context: ScenarioContext) {
  const app = await context.launchedApp();
  await addThroughDialog(context, [fixtureUrl("FX-SMALL")], "step1");
  const job = await waitForState(context, "small.bin", "complete", 30_000);
  await pressDelete(context, "small.bin");
  return { app, job, dialog: await readConfirm(app.browser, 2_000) };
}

/** Selects the row as a person does (a click) and presses Delete. */
async function pressDelete(context: ScenarioContext, name: string): Promise<void> {
  const app = await context.launchedApp();
  await rowFor(app, name).click();
  await press(context.hypervisor, ["delete"]);
}

type DialogExpectation = { title: string; body: RegExp; check: ConfirmDialog["checks"][number]; buttons: string };

/** Whether the dialog has exactly the documented title, body, one checkbox in its default state, and buttons. */
function isDialog(dialog: ConfirmDialog, expected: DialogExpectation): boolean {
  return [
    dialog.title === expected.title,
    expected.body.test(dialog.body),
    JSON.stringify(dialog.checks) === JSON.stringify([expected.check]),
    dialog.buttons.join("/") === expected.buttons,
  ].every(Boolean);
}

function waitForJobCount(context: ScenarioContext, count: number, boundMs: number) {
  return waitFor(`${count} jobs listed`, boundMs, async () => {
    const jobs = await engineOf(context).jobs();
    return jobs.length === count ? jobs : undefined;
  });
}

const REM1 = {
  asked: spec("1.1", [`${CONFIRM}: Remove (finished) row`], "title \"Remove small.bin from the list?\", the body, \"Move the file to the Trash\" unchecked, Keep / Remove", "S2"),
  kept: spec("2.1", [SAFE], "Enter answers Keep: the job is still listed", "S1"),
  toast: spec("3.1", [`${CONFIRM}, After confirming: "Removed 1 download." with **Undo** (P-22)`], "toast exactly \"Removed 1 download.\" with Undo", "S3"),
  file: spec("3.2", [`${CONFIRM}: "The file stays on disk unless you choose otherwise."`], "small.bin still in the folder, SHA-256 unchanged", "S1"),
  undone: spec("4.1", [`${CONFIRM}, Undo: "It brings back every job the toast counts, with its id, state, queue, and place in the queue."`], "the job is back with the same id, state Completed", "S2"),
};

async function runRem01(context: ScenarioContext): Promise<boolean> {
  const { record, hypervisor } = context;
  const { app, job, dialog } = await completeAndDelete(context);
  const shots = await context.evidence.step("step1-dialog", app);
  const isAsked = isDialog(dialog, {
    title: "Remove small.bin from the list?",
    body: /^The file stays on disk unless you choose otherwise\.$/,
    check: { label: "Move the file to the Trash", isChecked: false },
    buttons: "Keep/Remove",
  });
  record.verify(REM1.asked, { isMet: isAsked, observed: describeConfirm(dialog), evidence: shots });
  await press(hypervisor, ["ret"]);
  await waitForGone(app.browser, ".bw-confirm", 2_000);
  const kept = await engineOf(context).jobs();
  record.verify(REM1.kept, { isMet: kept.length === 1, observed: `${kept.length} jobs after Enter`, evidence: await context.evidence.step("step2-kept", app) });
  await pressDelete(context, "small.bin");
  await readConfirm(app.browser, 2_000);
  await clickConfirmButton(app.browser, "Remove");
  const toast = await waitForToast(app.browser, 2_000);
  const toastShots = await context.evidence.step("step3-toast", app);
  record.verify(REM1.toast, { isMet: toast.startsWith("Removed 1 download.") && toast.includes("Undo"), observed: toast, evidence: toastShots });
  const file = await downloadedFile(context, "small.bin");
  record.verify(REM1.file, { isMet: file.sha256 === SMALL_DIGEST, observed: file.describe(), evidence: toastShots });
  await clickToastAction(app.browser, "Undo");
  const back = await waitForJobCount(context, 1, 2_000);
  const isBack = back[0]?.id === job.id && back[0]?.state === "complete";
  record.verify(REM1.undone, { isMet: isBack, observed: `before: ${job.id}; after: ${JSON.stringify(back[0])}`, evidence: await context.evidence.step("step4-undone", app) });
  return file.sha256 === SMALL_DIGEST && isBack;
}

const REM2 = {
  toast: spec("1.1", [`${CONFIRM}, After confirming: "Moved 1 file to the Trash." with **Undo** (P-22)`], "toast exactly \"Moved 1 file to the Trash.\" with Undo", "S3"),
  trashed: spec("1.2", [`${CONFIRM}: "Files go to the Trash or Recycle Bin, never deleted outright"`], "small.bin gone from the folder and in the freedesktop trash with its SHA-256", "S1"),
  restored: spec("2.1", [`${CONFIRM}, Undo: "Files moved to the Trash go back to the names they had, on every system"`], "small.bin back at its path with its SHA-256; the trash no longer holds it", "S1"),
};

async function runRem02(context: ScenarioContext): Promise<boolean> {
  const { record, guest } = context;
  const { app } = await completeAndDelete(context);
  await setConfirmCheck(app.browser, "Move the file to the Trash", true);
  await clickConfirmButton(app.browser, "Remove");
  const toast = await waitForToast(app.browser, 2_000);
  const shots = await context.evidence.step("step1-toast", app);
  record.verify(REM2.toast, { isMet: toast.startsWith("Moved 1 file to the Trash.") && toast.includes("Undo"), observed: toast, evidence: shots });
  const atPath = await downloadedFile(context, "small.bin");
  const inTrash = await guestSha256(guest, TRASHED.replace("~", "/home/qa"));
  const isTrashed = !atPath.sha256 && inTrash === SMALL_DIGEST;
  record.verify(REM2.trashed, { isMet: isTrashed, observed: `${atPath.describe()}; trash: ${inTrash ?? "missing"}`, evidence: shots });
  await clickToastAction(app.browser, "Undo");
  await waitForJobCount(context, 1, 5_000);
  const back = await downloadedFile(context, "small.bin");
  const stillTrashed = await guestSha256(guest, TRASHED.replace("~", "/home/qa"));
  const isRestored = back.sha256 === SMALL_DIGEST && !stillTrashed;
  record.verify(REM2.restored, { isMet: isRestored, observed: `${back.describe()}; trash: ${stillTrashed ?? "empty"}`, evidence: await context.evidence.step("step2-undone", app) });
  return isTrashed && isRestored;
}

const CAN = {
  asked: spec("1.1", [`${CONFIRM}: Cancel (incomplete) row`, "DESIGN §2: sizes with one decimal"], "title \"Cancel large.bin?\", body \"{size} downloaded so far.\", \"Delete downloaded data\" checked, Keep downloading / Cancel download", "S2"),
  continued: spec("2.1", [SAFE], "Esc answers Keep downloading: progress keeps increasing", "S1"),
  cancelled: spec("3.1", [`${CONFIRM}, After confirming: "Cancel | None; partial data is deleted"`], "no toast; no part file; nothing at the final path", "S2"),
};

async function runCan01(context: ScenarioContext): Promise<boolean> {
  const { record, hypervisor } = context;
  const app = await context.launchedApp();
  await addThroughDialog(context, [fixtureUrl("FX-LARGE")], "step1");
  await waitForProgress(context, "large.bin", 0.1, 20_000);
  await pressDelete(context, "large.bin");
  const dialog = await readConfirm(app.browser, 2_000);
  const shots = await context.evidence.step("step1-dialog", app);
  const isAsked = isDialog(dialog, {
    title: "Cancel large.bin?",
    body: /^\d+(\.\d)? (B|KB|MB|GB) downloaded so far\.$/,
    check: { label: "Delete downloaded data", isChecked: true },
    buttons: "Keep downloading/Cancel download",
  });
  record.verify(CAN.asked, { isMet: isAsked, observed: describeConfirm(dialog), evidence: shots });
  await press(hypervisor, ["esc"]);
  await waitForGone(app.browser, ".bw-confirm", 2_000);
  const before = (await engineOf(context).jobs())[0]?.completedBytes ?? 0;
  const later = await waitForJob(context, "large.bin", { label: "progress grows", boundMs: 5_000, isMet: (job) => job.completedBytes > before }).catch(() => undefined);
  record.verify(CAN.continued, { isMet: Boolean(later), observed: `bytes ${before} → ${later?.completedBytes ?? "no change in 5 s"}`, evidence: await context.evidence.step("step2-continued", app) });
  await pressDelete(context, "large.bin");
  await readConfirm(app.browser, 2_000);
  await clickConfirmButton(app.browser, "Cancel download");
  await waitForJobCount(context, 0, 5_000);
  const toast = await app.browser.execute(() => (document.querySelector(".bw-toast-host") as HTMLElement | null)?.innerText.trim() ?? "");
  const parts = await partFiles(context, "large.bin");
  const atFinal = await downloadedFile(context, "large.bin");
  const isClean = !toast && parts.length === 0 && !atFinal.sha256;
  record.verify(CAN.cancelled, { isMet: isClean, observed: `toast: ${JSON.stringify(toast)}; part files: ${parts.join(", ") || "none"}; ${atFinal.describe()}`, evidence: await context.evidence.step("step3-cancelled", app) });
  return Boolean(later) && isClean;
}

export const REMOVE_SCENARIOS: Scenario[] = [
  { id: "QA-REM-01", title: "Remove a finished download and keep its file", checks: Object.values(REM1), run: runRem01 },
  { id: "QA-REM-02", title: "Remove a finished download and send its file to the Trash", checks: Object.values(REM2), run: runRem02 },
  { id: "QA-CAN-01", title: "Cancel an unfinished download", checks: Object.values(CAN), run: runCan01 },
];
