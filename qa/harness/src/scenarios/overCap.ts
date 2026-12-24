import { addDialogRows, clickDownload, openAddDialog, waitForMainWindow } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import { FIXTURE_ORIGIN } from "../run/context.ts";
import { copyFileThroughEditor } from "./steps/clipboard.ts";
import { machineOf, waitForGone, waitForToast } from "./steps/dialogs.ts";
import { engineOf } from "./steps/jobs.ts";

const MENU = 'FEATURES §F-5.1 Context menu: "**Copy URL**, **Open**, **Reveal**, **Edit…**, and **Re-download** act on up to 1,000 selected downloads. With more selected they are disabled, together, followed by one line that can\'t be chosen, \\"Select at most 1,000 downloads for these.\\" … the multi-selection pane shows the same line under its actions, and their shortcuts show the toast \\"Select at most 1,000 downloads for this.\\". Every other action works at any size."';
const NOTE = "Select at most 1,000 downloads for these.";
const TOAST = "Select at most 1,000 downloads for this.";
const CAPPED = ["Copy URL", "Open", "Reveal", "Edit…", "Re-download"];
const COUNT = 1_001;

const spec = (id: string, expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs: [MENU], expected, severityIfFail });
const LSU2 = {
  added: spec("1.1", `${COUNT} links pasted into the add dialog are added: the engine lists ${COUNT} downloads within 120 s of Download`, "S2"),
  menu: spec("2.1", `with all ${COUNT} selected (Ctrl+A), the context menu (Shift+F10) lists Copy URL, each of the five capped actions it lists is disabled, the line "${NOTE}" follows them once, and Remove… is not disabled`, "S2"),
  pane: spec("2.2", `the detail pane reads "${COUNT} selected" (as the app writes the number) and shows the line "${NOTE}"`, "S3"),
  copy: spec("3.1", `Ctrl+C in the list shows the toast "${TOAST}"`, "S3"),
  edit: spec("3.2", `Ctrl+E in the list shows the toast "${TOAST}" and opens no sheet`, "S3"),
};

type MenuRow = { label: string; isDisabled: boolean; role: string };

/** Runs in the window: the open context menu's rows in order. */
function readMenu(): MenuRow[] {
  const rows = [...document.querySelectorAll('[role="menu"] [role="menuitem"], [role="menu"] [role="note"], [role="menu"] [data-note]')];
  return rows.map((row) => ({
    label: (row as HTMLElement).innerText.replace(/\s+/g, " ").trim(),
    isDisabled: row.getAttribute("aria-disabled") === "true" || row.hasAttribute("disabled") || row.hasAttribute("data-disabled"),
    role: row.getAttribute("role") ?? "",
  }));
}

/** The links: one 1 KiB file, made distinct by a query, so 1,001 downloads cost about 1 MB. */
function links(): string[] {
  const path = fixtureById("FX-TINY").path;
  return Array.from({ length: COUNT }, (_, index) => `${FIXTURE_ORIGIN}${path}?n=${index + 1}`);
}

async function addAll(context: ScenarioContext): Promise<boolean> {
  const machine = await machineOf(context);
  await copyFileThroughEditor(context, links().join("\n"));
  await openAddDialog(machine, 5_000);
  await press(context.hypervisor, ["ctrl", "v"]);
  // The dialog draws only the rows in view, so "probed" is read as: rows are listed and none says Checking, twice 2 s apart.
  let wasQuiet = false;
  const rows = await waitFor("every pasted row probed", 300_000, async () => {
    await new Promise((resolve) => setTimeout(resolve, 2_000));
    const now = await addDialogRows(machine.app);
    const isQuiet = now.count > 0 && !now.isChecking;
    const isDone = isQuiet && wasQuiet;
    wasQuiet = isQuiet;
    return isDone ? now : undefined;
  }).catch(async () => addDialogRows(machine.app));
  const shots = await context.evidence.step("step1-dialog", machine.app);
  await clickDownload(machine.app, 10_000).catch(() => undefined);
  await waitForGone(machine.app.browser, "#add-inputs", 60_000).catch(() => undefined);
  const engine = engineOf(context);
  const listed = await waitFor("the engine lists every download", 120_000, async () => {
    const jobs = await engine.jobs();
    return jobs.length >= COUNT ? jobs.length : undefined;
  }).catch(async () => (await engine.jobs()).length);
  context.record.verify(LSU2.added, { isMet: listed === COUNT, observed: `rows the add dialog had drawn (it draws only those in view): ${rows.count} (still checking: ${rows.isChecking})\ndownloads the engine lists: ${listed}`, evidence: shots });
  return listed === COUNT;
}

async function checkMenuAndPane(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await app.browser.$$(".job-row")[0]?.click();
  await press(context.hypervisor, ["ctrl", "a"]);
  await press(context.hypervisor, ["shift", "f10"]);
  await waitFor("the context menu opens", 5_000, async () => ((await app.browser.$('[role="menu"]').isExisting()) ? true : undefined));
  const rows = await app.browser.execute(readMenu);
  const menuText = await app.browser.execute(() => (document.querySelector('[role="menu"]') as HTMLElement).innerText);
  const shots = await context.evidence.step("step2-menu", app);
  const capped = rows.filter((row) => CAPPED.includes(row.label));
  const remove = rows.find((row) => row.label.startsWith("Remove"));
  const isMenuMet = capped.some((row) => row.label === "Copy URL") && capped.every((row) => row.isDisabled) && menuText.split(NOTE).length === 2 && remove?.isDisabled === false;
  context.record.verify(LSU2.menu, { isMet: isMenuMet, observed: `menu rows in order:\n${rows.map((row) => `  ${row.label} | disabled: ${row.isDisabled} | role: ${row.role}`).join("\n")}\nmenu text:\n${menuText}`, evidence: shots });
  await press(context.hypervisor, ["esc"]);
  const body = await app.browser.execute(() => document.body.innerText);
  const heading = /[\d,.\s]+ selected/.exec(body)?.[0].trim() ?? "(no \"selected\" heading)";
  const isPaneMet = heading.replace(/\D/g, "") === String(COUNT) && body.includes(NOTE);
  context.record.verify(LSU2.pane, { isMet: isPaneMet, observed: `pane heading: ${heading}\nthe line is on the page with the menu closed: ${body.includes(NOTE)}`, evidence: await context.evidence.step("step2-pane", app) });
  return isMenuMet && isPaneMet;
}

async function checkShortcut(context: ScenarioContext, key: "c" | "e", check: CheckSpec): Promise<boolean> {
  const app = await context.launchedApp();
  await waitFor("earlier toasts gone", 15_000, async () => ((await app.browser.execute(() => (document.querySelector(".bw-toast-host") as HTMLElement | null)?.innerText.trim() ?? "")) === "" ? true : undefined)).catch(() => undefined);
  await press(context.hypervisor, ["ctrl", key]);
  const toast = await waitForToast(app.browser, 5_000).catch(() => "(no toast within 5 s)");
  const dialogs = await app.browser.execute(() => document.querySelectorAll('[role="dialog"], [role="alertdialog"]').length);
  const isMet = toast.includes(TOAST) && dialogs === 0;
  context.record.verify(check, { isMet, observed: `toast: ${toast}\ndialogs or sheets open: ${dialogs}`, evidence: await context.evidence.step(`step3-ctrl-${key}`, app) });
  if (dialogs > 0) await press(context.hypervisor, ["esc"]);
  return isMet;
}

async function runLsu2(context: ScenarioContext): Promise<boolean> {
  await waitForMainWindow(await context.launchedApp(), 30_000);
  if (!(await addAll(context))) throw new Error(`step 1 failed: the engine does not list ${COUNT} downloads, so the over-1,000 selection cannot be made`);
  const isMenuMet = await checkMenuAndPane(context);
  const isCopyMet = await checkShortcut(context, "c", LSU2.copy);
  const isEditMet = await checkShortcut(context, "e", LSU2.edit);
  return isMenuMet && isCopyMet && isEditMet;
}

export const OVER_CAP_SCENARIOS: Scenario[] = [
  { id: "QA-LSU-02", title: "More than 1,000 selected: five actions are disabled with a reason", checks: Object.values(LSU2), run: runLsu2 },
];
