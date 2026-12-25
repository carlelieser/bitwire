import { clickDownload, openAddDialog, typeLinks } from "../app/screens.ts";
import type { AppSession } from "../app/session.ts";
import { press, withText } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { machineOf, openAndType, waitForGone, waitForProbed, waitForSteadyDialog } from "./steps/dialogs.ts";
import { fixtureUrl, listDownloads } from "./steps/files.ts";
import { engineOf, waitForState } from "./steps/jobs.ts";

const ONE = 'FEATURES §F-5.1 Add dialog (#248, P-64): "until it is built, every row is asked about, checked or not, and a link given twice in one add shows no line; the add makes one download of it, from the first of its rows"';
const ASKED = 'FEATURES §F-5.1 Add dialog, messages: "Already in downloads ({state})" with "Segmented control: **Skip** (default), **Add again**, **Replace**"';
const LATER = 'FEATURES §F-5.1 Add dialog: "The call is `read` scope, so the answer shows once the engine is reached; until then the row shows no status and the add decides, as it always does."';
const DUPLICATE = "Already in downloads";

const spec = (id: string, docRefs: string[], expected: string): CheckSpec => ({ id, docRefs, expected, severityIfFail: "S3" });
const CHECKS = {
  listed: spec("1.1", [ONE], "a link entered twice, once with a login in it, lists two rows with no duplicate line on either"),
  one: spec("1.2", [ONE], "Download makes one download of it: one job and one file"),
  asked: spec("2.1", [ASKED], `entered the same way once it is a download, the first row reads "${DUPLICATE} (completed)" with Skip selected`),
  again: spec("2.2", [ONE], "with Add again chosen on every row that offers it, Download makes one more download, not two (issue #372)"),
  held: spec("3.1", [LATER], "while the engine is held, a row for a link that is a download shows no duplicate line and the dialog shows no alert"),
  answered: spec("3.2", [LATER], `once the engine runs again the row reads "${DUPLICATE} (completed)" within 15 s, the dialog left open`),
  reopened: spec("4.1", [LATER], "closed while a check was waiting and opened again after the engine ran, the dialog lists no row and no duplicate line"),
  fresh: spec("4.2", [ASKED], "a link that is not a download, typed then, gets no duplicate line"),
};

type Row = { name: string; isChecked: boolean; duplicate: string; choices: string; status: string };
type Dialog = { rows: Row[]; alerts: string; isDownloadOn: boolean };

const readDialog = (app: AppSession) =>
  app.browser.execute(() => {
    const dialog = document.getElementById("add-inputs")?.closest('[role="alertdialog"], [role="dialog"]');
    const text = (element: Element | null | undefined) => (element instanceof HTMLElement ? element.innerText.trim().replaceAll("\n", " ") : "");
    const rows = [...(dialog?.querySelectorAll(".add-entry") ?? [])].map((row) => ({
      name: text(row.querySelector(".add-entry-name")),
      isChecked: row.querySelector<HTMLInputElement>('input[type="checkbox"]')?.checked ?? false,
      duplicate: text(row.querySelector(".add-entry-duplicate > span")),
      choices: text(row.querySelector(".bw-segmented")),
      status: text(row.querySelector(".add-entry-status")),
    }));
    const download = [...(dialog?.querySelectorAll("button") ?? [])].find((button) => button.textContent?.trim() === "Download");
    return { rows, alerts: [...(dialog?.querySelectorAll('[role="alert"]') ?? [])].map(text).join(" / "), isDownloadOn: download !== undefined && !download.disabled };
  }) as Promise<Dialog>;

const describe = (dialog: Dialog) =>
  `${dialog.rows.length} row(s); alerts in the dialog: ${dialog.alerts || "(none)"}; Download ${dialog.isDownloadOn ? "on" : "off"}\n${dialog.rows.map((row, index) => `  row ${index + 1}: ${row.name} | ${row.isChecked ? "checked" : "unchecked"} | status: ${row.status || "(none)"} | duplicate line: ${row.duplicate || "(none)"} | choice: ${row.choices || "(none offered)"}`).join("\n")}`;

/** The same link written two ways the dialog lists apart: the second holds a made-up login. */
const twice = () => [fixtureUrl("FX-SMALL"), fixtureUrl("FX-SMALL").replace("://", "://qa:made-up@")];

async function stepTwice(context: ScenarioContext, app: AppSession): Promise<boolean> {
  await openAndType(context, twice(), 15_000);
  await waitForSteadyDialog(app, 5_000);
  const dialog = await readDialog(app);
  const isListed = dialog.rows.length === 2 && dialog.rows.every((row) => row.duplicate === "");
  context.record.verify(CHECKS.listed, { isMet: isListed, observed: describe(dialog), evidence: await context.evidence.step("step1-entered-twice", app) });
  await clickDownload(app, 5_000);
  await waitForGone(app.browser, "#add-inputs", 5_000);
  await waitForState(context, "small.bin", "complete", 60_000);
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  const jobs = await engineOf(context).jobs();
  const files = await listDownloads(context);
  const isOne = jobs.length === 1 && files.join() === "small.bin";
  context.record.verify(CHECKS.one, { isMet: isOne, observed: `${jobs.length} job(s): ${jobs.map((job) => `${job.name} ${job.state}`).join(", ")}; folder: ${files.join(", ")}`, evidence: await context.evidence.step("step1-added", app) });
  return isListed && isOne;
}

async function stepAgain(context: ScenarioContext, app: AppSession): Promise<boolean> {
  await openAndType(context, twice(), 15_000);
  await waitForSteadyDialog(app, 5_000);
  const dialog = await readDialog(app);
  const first = dialog.rows[0];
  const isAsked = first !== undefined && first.duplicate === `${DUPLICATE} (completed)` && first.choices.includes("Skip");
  context.record.verify(CHECKS.asked, { isMet: isAsked, observed: describe(dialog), evidence: await context.evidence.step("step2-already-a-download", app) });
  const rows = await app.browser.$$(".add-entry");
  let chosen = 0;
  for (const row of rows) {
    if (!(await row.$(".bw-segmented").isExisting())) continue;
    await withText(await row.$(".bw-segmented"), "Add again").click();
    chosen += 1;
  }
  const shots = await context.evidence.step("step2-add-again-chosen", app);
  await clickDownload(app, 5_000);
  await waitForGone(app.browser, "#add-inputs", 5_000);
  await new Promise((resolve) => setTimeout(resolve, 15_000));
  const jobs = await engineOf(context).jobs();
  const isOneMore = jobs.length === 2;
  context.record.verify(CHECKS.again, { isMet: isOneMore, observed: `Add again chosen on ${chosen} row(s)\n15 s after Download: ${jobs.length} job(s): ${jobs.map((job) => `${job.name} ${job.state}`).join(", ")}; folder: ${(await listDownloads(context)).join(", ")}`, evidence: shots });
  return isAsked && isOneMore;
}

const signal = (context: ScenarioContext, name: "STOP" | "CONT") => context.guest.exec(`pid=$(pgrep -x bitwired | head -1); test -n "$pid" && kill -${name} "$pid"; echo "$pid"`);

async function stepHeld(context: ScenarioContext, app: AppSession): Promise<boolean> {
  const machine = await machineOf(context);
  await openAddDialog(machine, 5_000);
  const pid = (await signal(context, "STOP")).trim();
  await typeLinks(machine, [fixtureUrl("FX-SMALL")]);
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  const held = await readDialog(app);
  const isQuiet = held.alerts === "" && held.rows.every((row) => row.duplicate === "");
  context.record.verify(CHECKS.held, { isMet: isQuiet, observed: `engine (pid ${pid}) held with kill -STOP; 5 s after the link was typed:\n${describe(held)}`, evidence: await context.evidence.step("step3-engine-held", app) });
  await signal(context, "CONT");
  const answered = await waitFor("the duplicate line", 15_000, async () => ((await readDialog(app)).rows[0]?.duplicate ? readDialog(app) : undefined)).catch(() => readDialog(app));
  const isAnswered = answered.rows[0]?.duplicate === `${DUPLICATE} (completed)`;
  context.record.verify(CHECKS.answered, { isMet: isAnswered, observed: `after kill -CONT, the dialog left open:\n${describe(answered)}`, evidence: await context.evidence.step("step3-engine-runs", app) });
  return isQuiet && isAnswered;
}

async function stepReopen(context: ScenarioContext, app: AppSession): Promise<boolean> {
  const machine = await machineOf(context);
  await typeLinks(machine, [fixtureUrl("FX-SMALL").replace("://", "://qa:other@")]);
  await signal(context, "STOP");
  await new Promise((resolve) => setTimeout(resolve, 1_000));
  await press(context.hypervisor, ["esc"]);
  await new Promise((resolve) => setTimeout(resolve, 2_000));
  const afterEsc = (await app.browser.$("#add-inputs").isExisting()) ? "still open (Esc pressed once more)" : "closed";
  if (afterEsc !== "closed") await press(context.hypervisor, ["esc"]);
  await signal(context, "CONT");
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  await openAddDialog(machine, 5_000);
  const reopened = await readDialog(app);
  const isClean = reopened.rows.length === 0 && reopened.alerts === "";
  context.record.verify(CHECKS.reopened, { isMet: isClean, observed: `the dialog after the first Esc with the engine held: ${afterEsc}\nopened again 5 s after kill -CONT:\n${describe(reopened)}`, evidence: await context.evidence.step("step4-opened-again", app) });
  await typeLinks(machine, [fixtureUrl("FX-TINY")]);
  await waitForProbed(app, 15_000);
  await waitForSteadyDialog(app, 5_000);
  const fresh = await readDialog(app);
  const isFresh = fresh.rows.length === 1 && fresh.rows[0]?.duplicate === "";
  context.record.verify(CHECKS.fresh, { isMet: isFresh, observed: describe(fresh), evidence: await context.evidence.step("step4-fresh-link", app) });
  return isClean && isFresh;
}

async function runAdd20(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const isTwiceMet = await stepTwice(context, app);
  const isAgainMet = await stepAgain(context, app);
  const isHeldMet = await stepHeld(context, app).finally(() => signal(context, "CONT"));
  const isReopenMet = await stepReopen(context, app).finally(() => signal(context, "CONT"));
  return isTwiceMet && isAgainMet && isHeldMet && isReopenMet;
}

export const ADD_REPEAT_SCENARIOS: Scenario[] = [
  { id: "QA-ADD-20", title: "One link given twice in an add, and duplicate answers that come late", checks: Object.values(CHECKS), run: runAdd20 },
];
