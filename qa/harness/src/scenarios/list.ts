import { focusWindow, waitForMainWindow } from "../app/screens.ts";
import { press, typeText, withText } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { rowFor, waitForProgress, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const SIDEBAR = "FEATURES §F-5.1 Sidebar";
const LIST = "FEATURES §F-5.1 Job list";
const NAMES = ["small.bin", "report été.pdf", "file.iso", "large.bin"];

const LST1 = {
  counts: spec("1.1", [`${SIDEBAR}: "Each item shows a live count"`, `${SIDEBAR}, Counts: "**All** is every job, history included; a state's is the jobs in the engine states of its group"`, `${SIDEBAR}, Categories: "Every category, empty or not, each with its count"`, "FEATURES §F-3.3: categories by extension"], "All 4, Paused 1, Completed 3, the other states 0, Default 4, Documents 1, Disk images 1, Other 2, the other categories 0", "S2"),
  title: spec("1.2", [`${LIST}, Header: "View title | Left | Sidebar item name and job count in secondary text: \\"All · 1,284\\""`], "the title reads All · 4 and the list shows the four downloads", "S3"),
  found: spec("2.1", [`${LIST}, Header: "\`⌘/Ctrl+F\` focuses; matches name, URL, host (F-3.4) 150 ms after the last keystroke"`, `${LIST}, Search: "The count beside the view's name reads \\"12 of 1,284\\""`, `${SIDEBAR}, Counts: "a search changes the count beside the view's name … and no sidebar number"`], "Ctrl+F focuses the search; typing report shows only report été.pdf within 1 s, the title reads All · 1 of 4, and the sidebar numbers do not change", "S2"),
  none: spec("2.2", [`${LIST}, Search: "A search that finds nothing shows \\"No results for \\"{query}\\"\\" with **Clear search**, which empties the field and puts the focus in it"`], "zzzz shows No results for \"zzzz\" and Clear search; Clear search empties the field, focuses it, and the four downloads return", "S3"),
  escape: spec("2.3", [`${LIST}, Search: "\`Esc\` in a field that holds text clears it and keeps the focus."`], "Esc empties the field, the focus stays in it, and the four downloads return", "S3"),
  filter: spec("3.1", [`${LIST}, Filter: "The button reads \\"Filter\\", and \\"Filter · {n}\\" with \`n\` filters in force"`, `${LIST}, Filter: "Filters apply as they are set, with no Apply button and no wait"`], "ticking Paused in the Filter popover shows only large.bin at once and the button reads Filter · 1", "S2"),
  view: spec("3.2", [`${SIDEBAR}: "States — each job appears in exactly one"`, `${LIST}, Header: "View title … Sidebar item name and job count"`], "choosing Paused in the sidebar titles the list Paused · 1 and lists large.bin alone", "S2"),
};

/** Runs in the window: each sidebar item's label and count. */
function readSidebar(): Record<string, number> {
  const items = [...document.querySelectorAll(".sidebar-item")];
  return Object.fromEntries(items.map((item) => [item.querySelector(".sidebar-label")?.textContent?.trim() ?? "", Number(item.querySelector(".sidebar-count")?.textContent?.replace(/\D/g, "") ?? Number.NaN)]));
}

/** Runs in the window: the title, the rows' names in order, the search field's value, and whether it has the focus. */
function readList(): { title: string; rows: string[]; search: string; isSearchFocused: boolean; text: string } {
  const field = document.querySelector<HTMLInputElement>(".search-input");
  const rows = [...document.querySelectorAll(".job-row")].map((row) => row.querySelector("[title]")?.getAttribute("title") ?? "");
  const name = document.querySelector(".job-list-title h1")?.textContent?.trim() ?? "";
  const count = document.querySelector(".job-list-title .count")?.textContent?.replace(/\s+/g, " ").trim() ?? "";
  const title = count ? `${name} ${count}` : name;
  return { title, rows, search: field?.value ?? "", isSearchFocused: document.activeElement === field, text: document.body.innerText };
}

type ListView = ReturnType<typeof readList>;

async function waitForList(context: ScenarioContext, label: string, isWanted: (view: ListView) => boolean, boundMs: number): Promise<ListView> {
  const app = await context.launchedApp();
  let last = await app.browser.execute(readList);
  await waitFor(label, boundMs, async () => {
    last = await app.browser.execute(readList);
    return isWanted(last) ? true : undefined;
  }).catch(() => undefined);
  return last;
}

const describe = (view: ListView) => `title: ${view.title}\nrows: ${view.rows.join(", ")}\nsearch: "${view.search}" (focused: ${view.isSearchFocused})`;
const isAllFour = (view: ListView) => view.rows.length === 4 && NAMES.every((name) => view.rows.includes(name));

/** Adds the four downloads through the add dialog, then pauses large.bin with `Space` once it runs. */
async function addDownloads(context: ScenarioContext): Promise<void> {
  await addThroughDialog(context, ["FX-SMALL", "FX-CD", "FX-SIDECAR"].map(fixtureUrl), "setup-three");
  for (const name of NAMES.slice(0, 3)) await waitForState(context, name, "complete", 60_000);
  await addThroughDialog(context, [fixtureUrl("FX-LARGE")], "setup-large");
  await waitForProgress(context, "large.bin", 0.05, 30_000);
  await rowFor(await context.launchedApp(), "large.bin").click();
  await press(context.hypervisor, ["spc"]);
  await waitForState(context, "large.bin", "paused", 5_000);
}

const EXPECTED_COUNTS: Record<string, number> = { All: 4, Downloading: 0, Queued: 0, Waiting: 0, Paused: 1, Completed: 3, Failed: 0, Default: 4, Documents: 1, Archives: 0, Audio: 0, Video: 0, Images: 0, Programs: 0, "Disk images": 1, Other: 2 };

async function stepOverview(context: ScenarioContext): Promise<Record<string, number>> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  const isRight = (counts: Record<string, number>) => Object.entries(EXPECTED_COUNTS).every(([label, count]) => counts[label] === count);
  let counts = await app.browser.execute(readSidebar);
  await waitFor("sidebar counts", 5_000, async () => ((counts = await app.browser.execute(readSidebar)), isRight(counts) ? true : undefined)).catch(() => undefined);
  const view = await waitForList(context, "All · 4 with four rows", (v) => v.title.startsWith("All · 4") && isAllFour(v), 5_000);
  const shots = await context.evidence.step("step1-all", app);
  context.record.verify(LST1.counts, { isMet: isRight(counts), observed: JSON.stringify(counts), evidence: shots });
  context.record.verify(LST1.title, { isMet: view.title === "All · 4" && isAllFour(view), observed: describe(view), evidence: shots });
  return counts;
}

async function stepSearch(context: ScenarioContext, before: Record<string, number>): Promise<void> {
  const app = await context.launchedApp();
  await focusWindow({ app, hypervisor: context.hypervisor }, 2_000);
  await press(context.hypervisor, ["ctrl", "f"]);
  await typeText(context.hypervisor, "report");
  const found = await waitForList(context, "one match", (v) => v.rows.join() === "report été.pdf" && v.title === "All · 1 of 4", 1_000);
  const after = await app.browser.execute(readSidebar);
  const isSame = JSON.stringify(after) === JSON.stringify(before);
  const shots = await context.evidence.step("step2-found", app);
  const isFound = found.isSearchFocused && found.rows.join() === "report été.pdf" && found.title === "All · 1 of 4" && isSame;
  context.record.verify(LST1.found, { isMet: isFound, observed: `${describe(found)}\nsidebar unchanged: ${isSame}`, evidence: shots });
  await press(context.hypervisor, ["ctrl", "a"]);
  await typeText(context.hypervisor, "zzzz");
  const none = await waitForList(context, "no results", (v) => v.text.includes('No results for "zzzz"'), 2_000);
  const noneShots = await context.evidence.step("step2-none", app);
  await app.browser.$('//button[normalize-space(.)="Clear search"]').click();
  const cleared = await waitForList(context, "cleared", (v) => v.search === "" && isAllFour(v), 2_000);
  const isNone = none.text.includes('No results for "zzzz"') && cleared.search === "" && cleared.isSearchFocused && isAllFour(cleared);
  context.record.verify(LST1.none, { isMet: isNone, observed: `before: ${describe(none)}\nafter Clear search: ${describe(cleared)}`, evidence: noneShots });
}

async function stepEscape(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await typeText(context.hypervisor, "iso");
  await waitForList(context, "file.iso found", (v) => v.rows.join() === "file.iso", 2_000);
  await press(context.hypervisor, ["esc"]);
  const view = await waitForList(context, "cleared by Esc", (v) => v.search === "" && isAllFour(v), 2_000);
  const shots = await context.evidence.step("step2-escape", app);
  context.record.verify(LST1.escape, { isMet: view.search === "" && view.isSearchFocused && isAllFour(view), observed: describe(view), evidence: shots });
}

async function stepFilter(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await app.browser.$('//button[starts-with(normalize-space(.),"Filter")]').click();
  await withText(await app.browser.$(".filter-panel"), "Paused").click();
  const view = await waitForList(context, "only large.bin", (v) => v.rows.join() === "large.bin", 1_000);
  const label = (await app.browser.execute(() => [...document.querySelectorAll("button")].map((b) => b.textContent?.trim() ?? "").find((t) => t.startsWith("Filter")) ?? "")) as string;
  const shots = await context.evidence.step("step3-filter", app);
  context.record.verify(LST1.filter, { isMet: view.rows.join() === "large.bin" && label === "Filter · 1", observed: `${describe(view)}\nbutton: ${label}`, evidence: shots });
  await withText(await app.browser.$(".filter-panel"), "Paused").click();
  await press(context.hypervisor, ["esc"]);
  await app.browser.$('[data-view-key="state:paused"]').click();
  const paused = await waitForList(context, "Paused view", (v) => v.title === "Paused · 1" && v.rows.join() === "large.bin", 2_000);
  const viewShots = await context.evidence.step("step3-paused-view", app);
  context.record.verify(LST1.view, { isMet: paused.title === "Paused · 1" && paused.rows.join() === "large.bin", observed: describe(paused), evidence: viewShots });
}

async function runLst01(context: ScenarioContext): Promise<boolean> {
  await addDownloads(context);
  const counts = await stepOverview(context);
  await stepSearch(context, counts);
  await stepEscape(context);
  await stepFilter(context);
  return context.record.checks.every((check) => check.verdict === "PASS");
}

export const LIST_SCENARIOS: Scenario[] = [
  { id: "QA-LST-01", title: "Find a download among many", checks: Object.values(LST1), run: runLst01 },
];
