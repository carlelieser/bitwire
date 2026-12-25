import { withText } from "../app/ui.ts";
import { addDialogRows, addDialogText, clickDownload, waitForCount } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { copyThroughEditor } from "./steps/clipboard.ts";
import { addThroughDialog, machineOf, openAndType, waitForGone, waitForProbed } from "./steps/dialogs.ts";
import { downloadedFile, expectedDigest, fixtureUrl, listDownloads, osSize } from "./steps/files.ts";
import { engineOf, UI_BOUND_MS, waitForCell, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({
  id,
  docRefs,
  expected,
  severityIfFail,
});

const F11 = "FEATURES §F-1.1";
const ADD_DIALOG = "FEATURES §F-5.1 Add dialog";

const ADD1 = {
  opened: spec("1.1", [`${ADD_DIALOG}: "**Opened by** \`⌘/Ctrl+N\`"`], "Ctrl+N opens the add dialog with the links field focused", "S2"),
  card: spec("2.1", [`${F11}: probes each and shows name, size, and type`, `${ADD_DIALOG}, Layout: summary card`, "FEATURES §F-5.1 Columns: Size in the OS convention", "DESIGN §2: one decimal"], "card shows small.bin, the size in the OS convention, and a type", "S3"),
  listed: spec("3.1", ["FEATURES §F-5.1 Sidebar, States: Completed maps `Complete`"], "the job is listed under Completed", "S1"),
  file: spec("3.2", ["FEATURES §F-4.2: \"Files appear at their final name only when complete and verified.\""], "only small.bin in the folder, with the fixture's SHA-256", "S1"),
  named: spec("4.1", ["FEATURES §F-4.2: name precedence, `Content-Disposition` `filename*` first"], "dialog and file are report été.pdf, with the fixture's SHA-256", "S2"),
};

async function runAdd01(context: ScenarioContext): Promise<boolean> {
  const { record, config } = context;
  const small = fixtureById("FX-SMALL");
  const first = await openAndType(context, [fixtureUrl("FX-SMALL")]);
  const app = await context.launchedApp();
  const probed = await context.evidence.step("step2-probed", app);
  record.verify(ADD1.opened, { isMet: first.isFocused, observed: `links field focused: ${first.isFocused}`, evidence: probed });
  const size = osSize(small.size, config.vm.platform);
  const hasCard = first.dialog.includes("small.bin") && first.dialog.includes(size);
  record.verify(ADD1.card, { isMet: hasCard, observed: `expected "${size}"; dialog:\n${first.dialog}`, evidence: probed });
  await clickDownload(app, 5_000);
  await waitForState(context, "small.bin", "complete", 30_000);
  const shown = await waitForCell(app, { name: "small.bin", column: "State" }, { pattern: /Completed/, boundMs: UI_BOUND_MS });
  const done = await context.evidence.step("step3-completed", app);
  const count = await waitForCount(app, "completed", 1, 2_000).then(() => "1", () => "not 1");
  const isListed = shown.text.includes("Completed") && count === "1";
  record.verify(ADD1.listed, { isMet: isListed, observed: `State cell: ${shown.text} (${shown.afterMs} ms after the engine's Complete); Completed count ${count}`, evidence: done });
  const file = await downloadedFile(context, "small.bin");
  const files = await listDownloads(context);
  const isRight = files.join() === "small.bin" && file.sha256 === expectedDigest(small);
  record.verify(ADD1.file, { isMet: isRight, observed: `folder: ${files.join(", ")}; ${file.describe()}`, evidence: done });
  const cd = fixtureById("FX-CD");
  const second = await addThroughDialog(context, [fixtureUrl("FX-CD")], "step4");
  await waitForState(context, "report été.pdf", "complete", 30_000);
  const named = await downloadedFile(context, "report été.pdf");
  const isNamed = second.dialog.includes("report été.pdf") && named.sha256 === expectedDigest(cd);
  const listing = (await listDownloads(context)).join(", ");
  const shots = [...second.shots, ...(await context.evidence.step("step4-completed", app))];
  record.verify(ADD1.named, { isMet: isNamed, observed: `dialog:\n${second.dialog}\nfolder: ${listing}; ${named.describe()}`, evidence: shots });
  return isRight && isNamed;
}

const ADD2 = {
  rows: spec("1.1", [`${F11}: multi-line paste creates one job per line`], "four rows listed", "S2"),
  alert: spec("1.2", [`${ADD_DIALOG}, messages: "{n} lines aren't valid URLs and were skipped." with **Show lines**`], "alert reads exactly \"2 lines aren't valid URLs and were skipped.\"; Show lines reveals both", "S3"),
  failed: spec("1.3", [`${ADD_DIALOG}, messages, Probe failed`, `${ADD_DIALOG}, Accept: 404 row unchecked`], "the 404 row is unchecked, \"Failed\", \"404 Not Found\"", "S2"),
  jobs: spec("2.1", [`${F11}: one job per line`], "exactly three jobs, each file with its fixture's SHA-256", "S1"),
};
const BAD_LINES = ["not a link", "www example"];
const ADD2_FILES = [["FX-SMALL", "small.bin"], ["FX-CD", "report été.pdf"], ["FX-SIDECAR", "file.iso"]] as const;

async function pasteSixLines(context: ScenarioContext): Promise<string> {
  const urls = ["FX-SMALL", "FX-CD", "FX-SIDECAR", "FX-404"].map(fixtureUrl);
  await copyThroughEditor(context, [...urls, ...BAD_LINES].join("\n"));
  const machine = await machineOf(context);
  await press(machine.hypervisor, ["ctrl", "v"]);
  await waitForProbed(machine.app, 5_000);
  return addDialogText(machine.app);
}

async function runAdd02(context: ScenarioContext): Promise<boolean> {
  const { record } = context;
  const dialog = await pasteSixLines(context);
  const app = await context.launchedApp();
  const shots = await context.evidence.step("step1-pasted", app);
  const rows = (await addDialogRows(app)).count;
  record.verify(ADD2.rows, { isMet: rows === 4, observed: `${rows} rows\n${dialog}`, evidence: shots });
  const alertText = "2 lines aren't valid URLs and were skipped.";
  await withText(await app.browser.$('[role="alertdialog"]'), "Show lines").click();
  const shown = await addDialogText(app);
  const isAlertRight = dialog.includes(alertText) && BAD_LINES.every((line) => shown.includes(line));
  const linesShot = await context.evidence.step("step1-lines", app);
  record.verify(ADD2.alert, { isMet: isAlertRight, observed: shown, evidence: linesShot });
  const missing = await app.browser.$('[role="alertdialog"] input[aria-label="Add missing.bin"]');
  const isUnchecked = (await missing.isExisting()) && !(await missing.isSelected());
  const isFailedRow = isUnchecked && shown.includes("Failed") && shown.includes("404 Not Found");
  record.verify(ADD2.failed, { isMet: isFailedRow, observed: `missing.bin unchecked: ${isUnchecked}`, evidence: shots });
  await clickDownload(app, 5_000);
  for (const [, name] of ADD2_FILES) await waitForState(context, name, "complete", 60_000);
  const jobs = await engineOf(context).jobs();
  const files = await Promise.all(ADD2_FILES.map(([id, name]) => downloadedFile(context, name).then((f) => ({ f, id }))));
  const isAllRight = jobs.length === 3 && files.every(({ f, id }) => f.sha256 === expectedDigest(fixtureById(id)));
  const doneShot = await context.evidence.step("step2-completed", app);
  const observed = `${jobs.length} jobs: ${jobs.map((j) => `${j.name} ${j.state}`).join(", ")}\n${files.map(({ f }) => f.describe()).join("\n")}`;
  record.verify(ADD2.jobs, { isMet: isAllRight, observed, evidence: doneShot });
  return isAllRight;
}

const ADD3 = {
  asked: spec("2.1", [`${ADD_DIALOG}, messages: "Already in downloads ({state})", segmented **Skip** (default) / **Add again** / **Replace**`, 'P-32: "{state} the State column\'s name for the job\'s state in lowercase, without its detail"'], "row reads \"Already in downloads (completed)\" with Skip selected", "S2"),
  told: spec("3.2", [`${ADD_DIALOG}, messages, Nothing to add: "\"Nothing to add: these links are already in downloads.\" when every checked row is a skipped duplicate" … "Disabled"`, 'DESIGN, Field message (P-113): "A button that is unavailable stays focusable, is announced as unavailable, and is described by the message that says why."'], "Download unavailable (disabled, or aria-disabled=\"true\" while focusable), and the line \"Nothing to add: these links are already in downloads.\" beside it", "S3"),
  skipped: spec("3.1", [`${ADD_DIALOG}, messages: "Skipped rows excluded"`], "still one job for the URL; no new file", "S2"),
  again: spec("4.1", [`${F11}: "A URL equal to an existing job's prompts: skip / add again / replace."`], "two jobs; the second file saved under a free name (small (1).bin)", "S2"),
  twice: spec("5.1", [`${ADD_DIALOG}, duplicates: "until it is built, every row is asked about, checked or not, and a link given twice in one add shows no line; the add makes one download of it, from the first of its rows"`, "P-98 (#372): one add makes one download of a link, whatever the rows send"], "the link already a download, typed as two rows that differ only in the login, every offered Add again chosen: Download makes one new download, not two", "S2"),
};

/**
 * Types the existing link as two rows that differ only in the login (the same text twice is one row), chooses
 * Add again on every row that offers it, and counts the new downloads.
 */
async function stepTwice(context: ScenarioContext, url: string): Promise<boolean> {
  const before = (await engineOf(context).jobs()).length;
  const typed = await openAndType(context, [url, url.replace("://", "://qa@")]);
  const app = await context.launchedApp();
  const rows = (await addDialogRows(app)).count;
  const offers = await app.browser.$('[role="alertdialog"]').$$('.//*[normalize-space(.)="Add again"][not(*)]');
  for (const offer of offers) await offer.click();
  const shots = await context.evidence.step("step5-twice-dialog", app);
  await clickDownload(app, 5_000);
  await waitForGone(app.browser, "#add-inputs", 5_000);
  // A second download would come at once with the first; 10 s without it is the one-download answer.
  const hasSecond = async () => ((await engineOf(context).jobs()).length >= before + 2 ? true : undefined);
  const isSettled = await waitFor("a second new download", 10_000, hasSecond).then(() => true, () => false);
  const added = (await engineOf(context).jobs()).length - before;
  shots.push(...(await context.evidence.step("step5-twice-added", app)));
  const observed = `rows: ${rows}; rows offering Add again: ${offers.length}; new downloads: ${added}${isSettled ? "" : " (no second came within 10 s)"}\n${typed.dialog}`;
  context.record.verify(ADD3.twice, { isMet: added === 1, observed, evidence: shots });
  return added === 1;
}

/** The selected segment's label in the add dialog, if any. */
function selectedSegment(browser: WebdriverIO.Browser): Promise<string> {
  return browser.execute(() => {
    const dialog = document.querySelector('[role="alertdialog"]');
    const picked = dialog?.querySelector('[aria-checked="true"], [aria-pressed="true"], [aria-selected="true"], [data-checked]');
    return picked instanceof HTMLElement ? picked.innerText.trim() : "(none selected)";
  });
}

/** The duplicate line as P-32 words it (the state in lowercase), with Skip selected. */
function recordDuplicateLine(context: ScenarioContext, seen: { dialog: string; segment: string; evidence: string[] }) {
  const isMet = seen.segment === "Skip" && seen.dialog.includes("Already in downloads (completed)");
  context.record.verify(ADD3.asked, { isMet, observed: `selected: ${seen.segment}\n${seen.dialog}`, evidence: seen.evidence });
}

const NOTHING_TO_ADD = "Nothing to add: these links are already in downloads.";

function downloadButton(app: { browser: WebdriverIO.Browser }) {
  return app.browser.$('[role="alertdialog"]').$('button.bw-button[data-variant="primary"]=Download');
}

/** Whether Download is unavailable: `disabled`, or `aria-disabled="true"` as DESIGN's focusable unavailable button. */
async function isDownloadUnavailable(app: { browser: WebdriverIO.Browser }): Promise<boolean> {
  const button = downloadButton(app);
  return !(await button.isEnabled()) || (await button.getAttribute("aria-disabled")) === "true";
}

async function runAdd03(context: ScenarioContext): Promise<boolean> {
  const { record } = context;
  const url = fixtureUrl("FX-SMALL");
  await addThroughDialog(context, [url], "step1");
  await waitForState(context, "small.bin", "complete", 30_000);
  const second = await openAndType(context, [url]);
  const app = await context.launchedApp();
  const askedShot = await context.evidence.step("step2-duplicate", app);
  const segment = await selectedSegment(app.browser);
  recordDuplicateLine(context, { dialog: second.dialog, segment, evidence: askedShot });
  const isDownloadOff = await isDownloadUnavailable(app);
  const isTold = isDownloadOff && second.dialog.includes(NOTHING_TO_ADD);
  record.verify(ADD3.told, { isMet: isTold, observed: `Download ${isDownloadOff ? "unavailable" : "available"}; line ${second.dialog.includes(NOTHING_TO_ADD) ? "shown" : "absent"}\n${second.dialog}`, evidence: askedShot });
  if (isDownloadOff) await press(context.hypervisor, ["esc"]);
  else await clickDownload(app, 5_000);
  await waitForGone(app.browser, "#add-inputs", 5_000);
  const afterSkip = await engineOf(context).jobs();
  const filesAfterSkip = await listDownloads(context);
  const isSkipped = afterSkip.length === 1 && filesAfterSkip.join() === "small.bin";
  const skipShot = await context.evidence.step("step3-skipped", app);
  record.verify(ADD3.skipped, { isMet: isSkipped, observed: `${afterSkip.length} jobs; folder: ${filesAfterSkip.join(", ")}`, evidence: skipShot });
  await openAndType(context, [url]);
  await withText(await app.browser.$('[role="alertdialog"]'), "Add again").click();
  await clickDownload(app, 5_000);
  await waitForState(context, "small (1).bin", "complete", 30_000);
  const copy = await downloadedFile(context, "small (1).bin");
  const jobs = await engineOf(context).jobs();
  const isAgain = jobs.length === 2 && copy.sha256 === expectedDigest(fixtureById("FX-SMALL"));
  const againShot = await context.evidence.step("step4-added-again", app);
  record.verify(ADD3.again, { isMet: isAgain, observed: `${jobs.map((j) => j.name).join(", ")}; ${copy.describe()}`, evidence: againShot });
  const isOnce = await stepTwice(context, url);
  return isSkipped && isAgain && isOnce;
}

export const ADD_SCENARIOS: Scenario[] = [
  { id: "QA-ADD-01", title: "Add one link and get the right file", checks: Object.values(ADD1), run: runAdd01 },
  { id: "QA-ADD-02", title: "Add several links at once, with bad lines", checks: Object.values(ADD2), run: runAdd02 },
  { id: "QA-ADD-03", title: "Adding a link that is already in the list", checks: Object.values(ADD3), run: runAdd03 },
];
