import { chooseSection, openSettings } from "../app/settings.ts";
import { waitForMainWindow } from "../app/screens.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import { guestSha256 } from "../guest/files.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addCategory, categoryLists, fillCategorySheet, sheetView, type CategoryItem } from "./steps/categorySheet.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { expectedDigest, fixtureUrl } from "./steps/files.ts";
import { engineOf, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const SECTION = "FEATURES §F-5.1 Settings, Categories";
const ROWS = `${SECTION}: "The section has two rows, **Built-in categories** and **Your categories**, each listing its setting's categories in their order (F-3.3)"`;
const ROW = `${SECTION}: "A category shows its name, its first six extensions and how many more, and its folder (or that it is named after the category inside the download folder), with **Edit…** and, for the person's own, **Remove**."`;
const SHEET = `${SECTION}: "**Extensions** (a tag list: Enter or a comma adds what was typed, …; a leading dot and capitals are dropped and a repeat kept once; a word that is not letters and digits, up to 16, is left out and named under the field)"`;
const ID = `${SECTION}: "A new category's id is its name's lowercase letters and digits joined by \`-\`, made unique with \`-2\`, \`-3\`, and so on"`;
const ASSIGN = 'FEATURES §F-3.3 Assignment: "A job\'s category is the first that lists its name\'s extension (any case; `.tar.gz` is `gz`), the person\'s categories before the built-in ones, each list in its order."';
const FOLDER = 'FEATURES §F-3.3 Folder: "With `storage.sort_by_category` on, a job added with no folder of its own and none from its queue goes to its category\'s folder"';
const DEFAULT_FOLDER = 'FEATURES §F-3.3 Folder: "A category\'s folder is its own, else a folder of its name inside `storage.default_dir`."';
const BUILTIN = "FEATURES §F-3.3 table: Documents, Archives, Audio, Video, Images, Programs, Disk images, Other";
const SIDEBAR = 'FEATURES §F-5.1 table, Sidebar: "All, states, queues, categories, tags (v1)"';

const BUILTIN_NAMES = ["Documents", "Archives", "Audio", "Video", "Images", "Programs", "Disk images", "Other"];
const BINS = "/home/qa/Bins";

const SET01 = {
  lists: spec("1.1", [ROWS, BUILTIN], `Built-in categories lists ${BUILTIN_NAMES.join(", ")}, in that order; Your categories is empty`, "S3"),
  row: spec("1.2", [ROW, BUILTIN], "Documents shows pdf, doc, docx, docm, odt, rtf and that 15 more exist; each built-in has Edit… and no Remove", "S3"),
  tags: spec("2.1", [SHEET], "typing .BIN, then bin, then a_b leaves one tag, bin; a_b is left out and named under the field", "S3"),
  added: spec("3.1", [ROW], `Your categories lists Raw data, bin, ${BINS}, with Edit… and Remove`, "S2"),
  id: spec("3.2", [ID], "categories.user holds one entry with id raw-data", "S3"),
  sorted: spec("4.1", [ASSIGN, FOLDER], `small.bin is in ${BINS} with the fixture's SHA-256, and its job's category is raw-data`, "S2"),
  builtin: spec("4.2", [ASSIGN, FOLDER, DEFAULT_FOLDER], "file.iso is in /home/qa/Downloads/Disk images with the fixture's SHA-256", "S2"),
  sidebar: spec("4.3", [SIDEBAR], "the sidebar's categories list Raw data", "S3"),
};

const describeItems = (items: CategoryItem[]) => items.map((item) => `${item.name} | ${item.extensions} | ${item.folder} | ${item.buttons.join(", ")}`).join("\n");

/** Turns Sort into category folders on in Settings → General and waits for the engine to have it. */
async function turnSortingOn(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await chooseSection({ app, hypervisor: context.hypervisor }, "General", 5_000);
  await app.browser.$('//*[contains(concat(" ",normalize-space(@class)," ")," setting ")][.//*[normalize-space(.)="Sort into category folders"]]//*[contains(@class,"bw-switch-track")]').click();
  await waitFor("storage.sort_by_category is on", 2_000, async () => ((await engineOf(context).settings())["storage.sort_by_category"] === true ? true : undefined));
}

async function stepLists(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await chooseSection({ app, hypervisor: context.hypervisor }, "Categories", 5_000);
  const lists = await categoryLists(app);
  const shots = await context.evidence.step("step1-categories", app);
  const isOrdered = JSON.stringify(lists.builtin.map((item) => item.name)) === JSON.stringify(BUILTIN_NAMES);
  context.record.verify(SET01.lists, { isMet: isOrdered && lists.user.length === 0, observed: `built-in:\n${describeItems(lists.builtin)}\nyours: ${lists.user.length === 0 ? lists.userText : describeItems(lists.user)}`, evidence: shots });
  const documents = lists.builtin.find((item) => item.name === "Documents");
  const isSummary = documents !== undefined && documents.extensions.startsWith("pdf, doc, docx, docm, odt, rtf") && /\b15 more\b/.test(documents.extensions);
  const isEditOnly = lists.builtin.every((item) => item.buttons.length === 1 && item.buttons[0] === `Edit ${item.name}`);
  context.record.verify(SET01.row, { isMet: isSummary && isEditOnly, observed: describeItems(lists.builtin), evidence: shots });
}

async function stepAdd(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const machine = { app, hypervisor: context.hypervisor };
  await fillCategorySheet(machine, { name: "Raw data", extensions: [".BIN,", "bin\n", "a_b\n"], folder: BINS });
  const sheet = await sheetView(app);
  const sheetShots = await context.evidence.step("step2-sheet", app);
  const isNamed = sheet.extensionsMessage.includes("a_b");
  context.record.verify(SET01.tags, { isMet: JSON.stringify(sheet.tags) === '["bin"]' && isNamed, observed: `tags: ${sheet.tags.join(", ")}\nunder the field: ${sheet.extensionsMessage || "(nothing)"}\n${sheet.text}`, evidence: sheetShots });
  await addCategory(machine, "Raw data", 5_000);
  const lists = await categoryLists(app);
  const shots = await context.evidence.step("step3-added", app);
  const row = lists.user.find((item) => item.name === "Raw data");
  const isRowRight = row !== undefined && row.extensions === "bin" && row.folder === BINS && JSON.stringify(row.buttons) === '["Edit Raw data","Remove Raw data"]';
  context.record.verify(SET01.added, { isMet: isRowRight, observed: lists.user.length ? describeItems(lists.user) : lists.userText, evidence: shots });
  const stored = (await engineOf(context).settings())["categories.user"] as { id?: string }[];
  context.record.verify(SET01.id, { isMet: stored.length === 1 && stored[0]?.id === "raw-data", observed: JSON.stringify(stored), evidence: [] });
  return isRowRight;
}

async function fileAt(context: ScenarioContext, path: string, fixtureId: string): Promise<{ isRight: boolean; observed: string }> {
  const sha256 = await guestSha256(context.guest, path);
  const expected = expectedDigest(fixtureById(fixtureId));
  const where = await context.guest.exec("find /home/qa -maxdepth 4 \\( -name 'small.bin*' -o -name 'file.iso*' \\) 2>/dev/null || true");
  return { isRight: sha256 === expected, observed: `${path}: ${sha256 ?? "missing"} (fixture ${expected})\nfiles found:\n${where}` };
}

async function stepDownloads(context: ScenarioContext, main: string): Promise<boolean> {
  const app = await context.launchedApp();
  await app.browser.switchToWindow(main);
  await addThroughDialog(context, [fixtureUrl("FX-SMALL"), fixtureUrl("FX-SIDECAR")], "step4-add");
  const small = await waitForState(context, "small.bin", "complete", 60_000);
  const iso = await waitForState(context, "file.iso", "complete", 60_000);
  const shots = await context.evidence.step("step4-downloaded", app);
  const smallFile = await fileAt(context, `${BINS}/small.bin`, "FX-SMALL");
  const isSorted = smallFile.isRight && small.category === "raw-data";
  context.record.verify(SET01.sorted, { isMet: isSorted, observed: `${smallFile.observed}\njob: ${JSON.stringify(small)}`, evidence: shots });
  const isoFile = await fileAt(context, `${context.config.guest.downloadsDir}/Disk images/file.iso`, "FX-SIDECAR");
  context.record.verify(SET01.builtin, { isMet: isoFile.isRight, observed: `${isoFile.observed}\njob: ${JSON.stringify(iso)}`, evidence: shots });
  const labels = await app.browser.execute(() => [...document.querySelectorAll(".sidebar-label")].map((label) => label.textContent?.trim() ?? ""));
  context.record.verify(SET01.sidebar, { isMet: labels.includes("Raw data"), observed: `sidebar: ${labels.join(", ")}`, evidence: shots });
  return isSorted;
}

async function runSet01(context: ScenarioContext): Promise<boolean> {
  await context.guest.exec(`mkdir -p ${BINS}`);
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  const main = await openSettings({ app, hypervisor: context.hypervisor }, 10_000);
  await turnSortingOn(context);
  await stepLists(context);
  const isAdded = await stepAdd(context);
  const isSorted = await stepDownloads(context, main);
  return isAdded && isSorted;
}

export const CATEGORY_SCENARIOS: Scenario[] = [
  { id: "QA-SET-01", title: "Add a category of my own and have downloads sorted into it", checks: Object.values(SET01), run: runSet01 },
];
