import { chooseSection, openSettings } from "../app/settings.ts";
import { waitForMainWindow } from "../app/screens.ts";
import type { Machine } from "../app/screens.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addCategory, categoryLists, FOLDER_FIELD, NAME_FIELD, openAddSheet, PRIMARY_BUTTON, sheetView, typeExtensions, typeOver, type SheetView } from "./steps/categorySheet.ts";
import { engineOf } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const SECTION = "FEATURES §F-5.1 Settings, Categories";
const WRONG = `${SECTION}: "**Save** (**Add** for a new category) is off while a name or folder is wrong. The window checks what the engine checks, and says it under the field before sending: a name that is not 1 to 64 characters, cannot be a folder's name, or that another category has (as the engine folds it, across both lists), and a folder that is not a full path, which it says as "Enter a full path." and not as a folder that does not exist"`;
const SHARED = `${SECTION}: "An extension another category lists is allowed, as the engine allows it; the field says which categories list it."`;
const REFUSED = `${SECTION}, Refused categories: a folder, "This folder doesn't exist, or Bitwire can't write to it."`;
const ROW = `${SECTION}: "A category shows its name, its first six extensions and how many more, and its folder (or that it is named after the category inside the download folder)"`;

const NO_FOLDER = "This folder doesn't exist, or Bitwire can't write to it.";
const MISSING = "/home/qa/NoSuchFolder";

const SET02 = {
  badName: spec("1.1", [WRONG], "with the name a/b, a message under Name says it cannot be a folder's name, and Add is off", "S3"),
  takenName: spec("2.1", [WRONG], "with the name video, a message under Name says another category has it, and Add is off", "S3"),
  relative: spec("3.1", [WRONG], 'with the folder clips, "Enter a full path." shows under Folder, and Add is off', "S3"),
  missing: spec("4.1", [REFUSED], `after Add with the folder ${MISSING}, "${NO_FOLDER}" shows under Folder, the sheet stays open with what was typed, and categories.user is still empty`, "S2"),
  shared: spec("5.1", [SHARED], "with the extension mp4, the field says Video lists it, and Add is on", "S3"),
  added: spec("6.1", [SHARED, ROW], "Clips is listed with mp4 and a folder named after it inside the download folder", "S2"),
};

const describeSheet = (sheet: SheetView) => `under Name: ${sheet.nameMessage || "(nothing)"}\nunder Extensions: ${sheet.extensionsMessage || "(nothing)"}\nunder Folder: ${sheet.folderMessage || "(nothing)"}\nprimary button: ${sheet.isSaveEnabled ? "on" : "off"}\n${sheet.text}`;

type Probe = { field: string; text: string; label: string };

/** Types over one field, lets the sheet settle and records how it shows then. */
async function probe(context: ScenarioContext, machine: Machine, input: Probe): Promise<{ sheet: SheetView; shots: string[] }> {
  await typeOver(machine, input.field, input.text);
  await machine.app.browser.pause(300);
  return { sheet: await sheetView(machine.app), shots: await context.evidence.step(input.label, machine.app) };
}

async function stepsBeforeSending(context: ScenarioContext, machine: Machine): Promise<void> {
  const bad = await probe(context, machine, { field: NAME_FIELD, text: "a/b", label: "step1-bad-name" });
  context.record.verify(SET02.badName, { isMet: /folder's name/.test(bad.sheet.nameMessage) && !bad.sheet.isSaveEnabled, observed: describeSheet(bad.sheet), evidence: bad.shots });
  const taken = await probe(context, machine, { field: NAME_FIELD, text: "video", label: "step2-taken-name" });
  context.record.verify(SET02.takenName, { isMet: /another category has/i.test(taken.sheet.nameMessage) && !taken.sheet.isSaveEnabled, observed: describeSheet(taken.sheet), evidence: taken.shots });
  await typeOver(machine, NAME_FIELD, "Clips");
  const relative = await probe(context, machine, { field: FOLDER_FIELD, text: "clips", label: "step3-relative-folder" });
  context.record.verify(SET02.relative, { isMet: relative.sheet.folderMessage === "Enter a full path." && !relative.sheet.isSaveEnabled, observed: describeSheet(relative.sheet), evidence: relative.shots });
}

async function stepRefused(context: ScenarioContext, machine: Machine): Promise<void> {
  const browser = machine.app.browser;
  await typeOver(machine, FOLDER_FIELD, MISSING);
  await browser.$(PRIMARY_BUTTON).click();
  const sheet = await waitFor("a message under Folder", 5_000, async () => {
    const now = await sheetView(machine.app);
    return now.folderMessage === "" ? undefined : now;
  }).catch(() => sheetView(machine.app));
  const shots = await context.evidence.step("step4-missing-folder", machine.app);
  const isOpen = await browser.$(NAME_FIELD).isExisting();
  const typed = isOpen ? `${await browser.$(NAME_FIELD).getValue()} | ${await browser.$(FOLDER_FIELD).getValue()}` : "(sheet closed)";
  const stored = JSON.stringify((await engineOf(context).settings())["categories.user"]);
  const isRefused = sheet.folderMessage === NO_FOLDER && typed === `Clips | ${MISSING}` && stored === "[]";
  context.record.verify(SET02.missing, { isMet: isRefused, observed: `typed: ${typed}\ncategories.user: ${stored}\n${describeSheet(sheet)}`, evidence: shots });
}

async function stepShared(context: ScenarioContext, machine: Machine): Promise<boolean> {
  await typeOver(machine, FOLDER_FIELD, "");
  await typeExtensions(machine, ["mp4\n"]);
  await machine.app.browser.pause(300);
  const sheet = await sheetView(machine.app);
  const shots = await context.evidence.step("step5-shared-extension", machine.app);
  context.record.verify(SET02.shared, { isMet: /\bVideo\b/.test(sheet.extensionsMessage) && sheet.isSaveEnabled, observed: describeSheet(sheet), evidence: shots });
  await addCategory(machine, "Clips", 5_000);
  const lists = await categoryLists(machine.app);
  const added = await context.evidence.step("step6-added", machine.app);
  const row = lists.user.find((item) => item.name === "Clips");
  const isAdded = row !== undefined && row.extensions === "mp4" && row.folder === "A folder named Clips in the download folder";
  context.record.verify(SET02.added, { isMet: isAdded, observed: row ? `${row.name} | ${row.extensions} | ${row.folder}` : lists.userText, evidence: added });
  return isAdded;
}

async function runSet02(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const machine = { app, hypervisor: context.hypervisor };
  await waitForMainWindow(app, 30_000);
  await openSettings(machine, 10_000);
  await chooseSection(machine, "Categories", 5_000);
  await openAddSheet(machine);
  await stepsBeforeSending(context, machine);
  await stepRefused(context, machine);
  return stepShared(context, machine);
}

export const CATEGORY_REFUSAL_SCENARIOS: Scenario[] = [
  { id: "QA-SET-02", title: "What the category sheet refuses", checks: Object.values(SET02), run: runSet02 },
];
