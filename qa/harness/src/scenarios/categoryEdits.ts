import { chooseSection, openSettings, settingsHandles } from "../app/settings.ts";
import { waitForMainWindow, type Machine } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import { guestSha256 } from "../guest/files.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addCategory, categoryLists, clickSettingsButton, fillCategorySheet, renameCategory } from "./steps/categorySheet.ts";
import { addThroughDialog, clickConfirmButton, describeConfirm, readConfirm, waitForGone } from "./steps/dialogs.ts";
import { expectedDigest, fixtureUrl } from "./steps/files.ts";
import { engineOf, waitForJob, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const SECTION = "FEATURES §F-5.1 Settings, Categories";
const EDITABLE = `${SECTION}: "Built-ins are editable, not deletable; **Restore built-in categories** resets them."`;
const KEEPS = 'FEATURES §F-3.3 When: "A change to the categories leaves jobs in the category they have; a job whose category is removed takes the one the rules give it then."';
const REMOVE_ROW = 'P-52 (QA-QB5), to be FEATURES §F-5.1 Confirmation dialogs, Remove category: "Remove {name}?"; one: "1 download in it will go to the category its name gives it. A category you chose by hand for it is forgotten. A file already saved stays where it is; if it hasn\'t started and sorting put it in this folder, it goes to the folder of the category it gets."; **Keep** / **Remove**';
const FINISHED = 'FEATURES §F-3.3 By hand: "A finished job takes a new category, and no other change."';
const RESTORE_ROW = 'FEATURES §F-5.1 Confirmation dialogs, Restore built-in categories: "Restore the built-in categories?"; "Their names, extensions, and folders go back to Bitwire\'s. Your own categories stay."; **Keep** / **Restore**';
const SAFE = 'FEATURES §F-5.1 Confirmation dialogs: "The safe button is the default and answers `Enter` and `Esc`"';

const BINS = "/home/qa/Bins";
const ONE_DOWNLOAD = "1 download in it will go to the category its name gives it. A category you chose by hand for it is forgotten. A file already saved stays where it is; if it hasn't started and sorting put it in this folder, it goes to the folder of the category it gets.";
const RESTORE_BODY = "Their names, extensions, and folders go back to Bitwire's. Your own categories stay.";

const SET03 = {
  renamed: spec("1.1", [EDITABLE, KEEPS], "the row reads Images of disks; file.iso's job is still in disk_images and its file is still in /home/qa/Downloads/Disk images", "S2"),
  asks: spec("2.1", [REMOVE_ROW, SAFE], "the dialog is titled Remove Raw data?, has the one-download text exactly and Keep and Remove, with Keep focused", "S3"),
  moved: spec("3.1", [KEEPS, FINISHED, REMOVE_ROW], "Raw data is gone; small.bin's job is in other; its file is still in /home/qa/Bins with the fixture's SHA-256, and no small.bin is anywhere else", "S1"),
  restoreAsks: spec("4.1", [RESTORE_ROW], "the dialog has the Restore title and text exactly, and Keep and Restore", "S3"),
  restored: spec("5.1", [EDITABLE, RESTORE_ROW], "the row reads Disk images again, and Your categories is as it was", "S2"),
};

type Windows = { main: string; settings: string };

/** The state QA-SET-01 ends in: sorting on, Raw data (bin → /home/qa/Bins), small.bin and file.iso complete. */
async function prepare(context: ScenarioContext): Promise<Windows> {
  await context.guest.exec(`mkdir -p ${BINS}`);
  const app = await context.launchedApp();
  const machine = { app, hypervisor: context.hypervisor };
  await waitForMainWindow(app, 30_000);
  const main = await openSettings(machine, 10_000);
  const settings = await app.browser.getWindowHandle();
  await chooseSection(machine, "General", 5_000);
  await app.browser.$('//*[contains(concat(" ",normalize-space(@class)," ")," setting ")][.//*[normalize-space(.)="Sort into category folders"]]//*[contains(@class,"bw-switch-track")]').click();
  await waitFor("storage.sort_by_category is on", 2_000, async () => ((await engineOf(context).settings())["storage.sort_by_category"] === true ? true : undefined));
  await chooseSection(machine, "Categories", 5_000);
  await fillCategorySheet(machine, { name: "Raw data", extensions: ["bin\n"], folder: BINS });
  await addCategory(machine, "Raw data", 5_000);
  await closeSettings(machine, main);
  await addThroughDialog(context, [fixtureUrl("FX-SMALL"), fixtureUrl("FX-SIDECAR")], "setup-add");
  await waitForState(context, "small.bin", "complete", 60_000);
  await waitForState(context, "file.iso", "complete", 60_000);
  await app.browser.switchToWindow(main);
  await openSettings(machine, 10_000);
  await chooseSection(machine, "Categories", 5_000);
  return { main, settings };
}

/** Closes the focused Settings window as the person would, with Alt+F4 on the real keyboard, and goes back to the main window. */
async function closeSettings(machine: Machine, main: string): Promise<void> {
  await waitFor("Settings has keyboard focus", 5_000, async () => ((await machine.app.browser.execute(() => document.hasFocus())) ? true : undefined));
  await press(machine.hypervisor, ["alt", "f4"]);
  await machine.app.browser.switchToWindow(main);
  await waitFor("Settings window closed", 5_000, async () => ((await settingsHandles(machine.app)).length === 0 ? true : undefined));
}

const describeNames = (lists: Awaited<ReturnType<typeof categoryLists>>) => `built-in: ${lists.builtin.map((item) => item.name).join(", ")}\nyours: ${lists.user.map((item) => item.name).join(", ") || "none"}`;

async function stepRename(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await renameCategory({ app, hypervisor: context.hypervisor }, { from: "Disk images", to: "Images of disks" });
  const lists = await categoryLists(app);
  const shots = await context.evidence.step("step1-renamed", app);
  const iso = await waitForState(context, "file.iso", "complete", 5_000);
  const path = `${context.config.guest.downloadsDir}/Disk images/file.iso`;
  const sha256 = await guestSha256(context.guest, path);
  const isKept = iso.category === "disk_images" && sha256 === expectedDigest(fixtureById("FX-SIDECAR"));
  context.record.verify(SET03.renamed, { isMet: lists.builtin.some((item) => item.name === "Images of disks") && isKept, observed: `${describeNames(lists)}\n${path}: ${sha256 ?? "missing"}\njob: ${JSON.stringify(iso)}`, evidence: shots });
}

async function stepRemove(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await clickSettingsButton(app, "Remove Raw data");
  const dialog = await readConfirm(app.browser, 10_000);
  const asked = await context.evidence.step("step2-remove-dialog", app);
  const isAsked = dialog.title === "Remove Raw data?" && dialog.body === ONE_DOWNLOAD && JSON.stringify([...dialog.buttons].sort()) === '["Keep","Remove"]' && dialog.focused === "Keep";
  context.record.verify(SET03.asks, { isMet: isAsked, observed: describeConfirm(dialog), evidence: asked });
  await clickConfirmButton(app.browser, "Remove");
  await waitForGone(app.browser, ".bw-confirm", 5_000);
  await waitFor("Raw data gone from Your categories", 5_000, async () => ((await categoryLists(app)).user.every((item) => item.name !== "Raw data") ? true : undefined));
  const small = await waitForJob(context, "small.bin", { label: "category is not raw-data", boundMs: 10_000, isMet: (job) => job.category !== "raw-data" }).catch(() => waitForState(context, "small.bin", "complete", 5_000));
  const shots = await context.evidence.step("step3-removed", app);
  await app.browser.pause(3_000);
  const kept = `${BINS}/small.bin`;
  const sha256 = await guestSha256(context.guest, kept);
  const found = (await context.guest.exec("find /home/qa -maxdepth 4 -name 'small.bin*' 2>/dev/null || true")).trim();
  const isKept = small.category === "other" && sha256 === expectedDigest(fixtureById("FX-SMALL")) && found === kept;
  context.record.verify(SET03.moved, { isMet: isKept, observed: `${describeNames(await categoryLists(app))}\n${kept}: ${sha256 ?? "missing"}\nfiles found 3 s after Remove:\n${found}\njob: ${JSON.stringify(small)}`, evidence: shots });
  return isKept;
}

async function stepRestore(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await clickSettingsButton(app, "Restore built-in categories");
  const dialog = await readConfirm(app.browser, 5_000);
  const asked = await context.evidence.step("step4-restore-dialog", app);
  const isAsked = dialog.title === "Restore the built-in categories?" && dialog.body === RESTORE_BODY && JSON.stringify([...dialog.buttons].sort()) === '["Keep","Restore"]';
  context.record.verify(SET03.restoreAsks, { isMet: isAsked, observed: describeConfirm(dialog), evidence: asked });
  await clickConfirmButton(app.browser, "Restore");
  await waitForGone(app.browser, ".bw-confirm", 5_000);
  const lists = await waitFor("built-in names settle", 5_000, async () => {
    const now = await categoryLists(app);
    return now.builtin.some((item) => item.name === "Disk images") ? now : undefined;
  }).catch(() => categoryLists(app));
  const shots = await context.evidence.step("step5-restored", app);
  const isRestored = lists.builtin.some((item) => item.name === "Disk images") && lists.builtin.every((item) => item.name !== "Images of disks") && lists.user.length === 0;
  context.record.verify(SET03.restored, { isMet: isRestored, observed: describeNames(lists), evidence: shots });
  return isRestored;
}

async function runSet03(context: ScenarioContext): Promise<boolean> {
  await prepare(context);
  await stepRename(context);
  const isKept = await stepRemove(context);
  const isRestored = await stepRestore(context);
  return isKept && isRestored;
}

export const CATEGORY_EDIT_SCENARIOS: Scenario[] = [
  { id: "QA-SET-03", title: "Edit a built-in category, remove my own, restore", checks: Object.values(SET03), run: runSet03 },
];
