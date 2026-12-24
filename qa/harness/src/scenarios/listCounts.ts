import { waitForMainWindow } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import type { JobView } from "../guest/engine.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog, clickConfirmButton, describeConfirm, readConfirm, waitForGone } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { engineOf, rowFor, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const SIDEBAR = "FEATURES §F-5.1 Sidebar, Counts";
const ENGINE = `${SIDEBAR}: "the numbers are the engine's, from one \`job.counts\` read (ARCHITECTURE §9.2) that gives every count at once: **All** is every job, history included; a state's is the jobs in the engine states of its group (the table above), so each job counts once in a state; a queue's and a category's are the jobs in it, a queue or category with none showing 0."`;
const WHEN = `${SIDEBAR}: "They are read when the window opens, and again after the events that change one (ARCHITECTURE §9.4): \`job.added\` and \`job.removed\`; … and \`events.resync\` and the engine's return. The read waits until those events pause for 150 ms, and at the latest 1 s after the first of them"`;
const TITLE = 'FEATURES §F-5.1 Job list, Header: "View title | Left | Sidebar item name and job count in secondary text: \\"All · 1,284\\""';
const SELECT_ALL = 'FEATURES §F-5.1 Selection and keyboard: "`⌘/Ctrl`+click, `Shift`+click, `⌘/Ctrl+A` | Toggle, range, select all"';
const REMOVE = 'FEATURES §F-5.1 Confirmation dialogs, Remove (finished): "Remove {n} downloads from the list?"; **Keep** / **Remove**';

const NAMES = ["small.bin", "report été.pdf", "file.iso"];
const CATEGORY_LABELS: Record<string, string> = { documents: "Documents", archives: "Archives", audio: "Audio", video: "Video", images: "Images", programs: "Programs", disk_images: "Disk images", other: "Other" };
const COUNT_BOUND_MS = 2_000;

const LSU1 = {
  added: spec("1.1", [ENGINE, WHEN, TITLE], "within 2 s of the three downloads completing, All, Completed and Default read 3, Documents, Disk images and Other read 1, every other item 0, and the title reads All · 3", "S2"),
  asked: spec("2.1", [SELECT_ALL, REMOVE], "Ctrl+A and Delete ask Remove 3 downloads from the list?", "S3"),
  removed: spec("2.2", [ENGINE, WHEN, TITLE], "within 2 s of the engine listing no download, every sidebar item reads 0 and the list shows no row", "S2"),
  returned: spec("3.1", [ENGINE, WHEN], "after the engine was killed and came back with one download, All, Completed and Default read 1 within 5 s of the engine answering again", "S2"),
};

type Window = { counts: Record<string, number>; title: string; rows: number };

/** Runs in the window: each sidebar item's number, the list's title, and how many rows it shows. */
function readWindow(): Window {
  const items = [...document.querySelectorAll(".sidebar-item")];
  const counts = Object.fromEntries(items.map((item) => [item.querySelector(".sidebar-label")?.textContent?.trim() ?? "", Number(item.querySelector(".sidebar-count")?.textContent?.replace(/\D/g, "") || Number.NaN)]));
  const name = document.querySelector(".job-list-title h1")?.textContent?.trim() ?? "";
  const count = document.querySelector(".job-list-title .count")?.textContent?.replace(/\s+/g, " ").trim() ?? "";
  return { counts, title: count ? `${name} ${count}` : name, rows: document.querySelectorAll(".job-row").length };
}

/** What the sidebar must read for these jobs, by FEATURES' rules; items the scenario does not name must read 0. */
function expectedCounts(jobs: JobView[]): Record<string, number> {
  const expected: Record<string, number> = { All: jobs.length, Completed: jobs.filter((job) => job.state === "complete").length, Default: jobs.length };
  for (const label of ["Downloading", "Queued", "Waiting", "Paused", "Failed", ...Object.values(CATEGORY_LABELS)]) expected[label] = 0;
  for (const job of jobs) {
    const label = CATEGORY_LABELS[String(job.category)];
    if (label) expected[label] = (expected[label] ?? 0) + 1;
  }
  return expected;
}

const wrongCounts = (seen: Window, expected: Record<string, number>) => Object.entries(expected).filter(([label, count]) => seen.counts[label] !== count).map(([label, count]) => `${label} reads ${seen.counts[label]}, the engine has ${count}`);

/** Polls the window until its counts match the engine's jobs or the bound passes; returns the last reading and what differs. */
async function settle(context: ScenarioContext, boundMs: number): Promise<{ seen: Window; wrong: string[]; jobs: JobView[] }> {
  const app = await context.launchedApp();
  const jobs = await engineOf(context).jobs();
  const expected = expectedCounts(jobs);
  let seen = await app.browser.execute(readWindow);
  await waitFor("sidebar counts match the engine", boundMs, async () => {
    seen = await app.browser.execute(readWindow);
    return wrongCounts(seen, expected).length === 0 ? true : undefined;
  }).catch(() => undefined);
  return { seen, wrong: wrongCounts(seen, expected), jobs };
}

const describe = (result: Awaited<ReturnType<typeof settle>>) =>
  `${result.wrong.length ? `differs: ${result.wrong.join("; ")}` : "every item matches the engine"}\nsidebar: ${Object.entries(result.seen.counts).map(([label, count]) => `${label} ${count}`).join(", ")}\ntitle: ${result.seen.title}; rows shown: ${result.seen.rows}\nengine: ${result.jobs.map((job) => `${job.name} (${job.state}, ${String(job.category)})`).join(", ") || "no downloads"}`;

async function stepAdded(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await addThroughDialog(context, ["FX-SMALL", "FX-CD", "FX-SIDECAR"].map(fixtureUrl), "step1-add");
  for (const name of NAMES) await waitForState(context, name, "complete", 60_000);
  const result = await settle(context, COUNT_BOUND_MS);
  const isRight = result.wrong.length === 0 && result.jobs.length === 3 && /^All\s*·\s*3$/.test(result.seen.title);
  context.record.verify(LSU1.added, { isMet: isRight, observed: describe(result), evidence: await context.evidence.step("step1-counts", app) });
}

async function stepRemoved(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await rowFor(app, "small.bin").click();
  await press(context.hypervisor, ["ctrl", "a"]);
  await press(context.hypervisor, ["delete"]);
  const dialog = await readConfirm(app.browser, 2_000);
  context.record.verify(LSU1.asked, { isMet: dialog.title === "Remove 3 downloads from the list?", observed: describeConfirm(dialog), evidence: await context.evidence.step("step2-dialog", app) });
  await clickConfirmButton(app.browser, "Remove");
  await waitForGone(app.browser, ".bw-confirm", 5_000);
  await waitFor("the engine lists no download", 5_000, async () => ((await engineOf(context).jobs()).length === 0 ? true : undefined));
  const result = await settle(context, COUNT_BOUND_MS);
  context.record.verify(LSU1.removed, { isMet: result.wrong.length === 0 && result.seen.rows === 0, observed: describe(result), evidence: await context.evidence.step("step2-counts", app) });
}

async function stepReturned(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await addThroughDialog(context, [fixtureUrl("FX-SMALL")], "step3-add");
  await waitFor("one completed download", 60_000, async () => ((await engineOf(context).jobs()).filter((job) => job.state === "complete").length === 1 ? true : undefined));
  const pid = (await context.guest.exec("pgrep -x bitwired")).trim();
  await context.guest.exec(`kill -KILL ${pid}`);
  await waitFor("another engine process answers", 60_000, async () => {
    const now = (await context.guest.exec("pgrep -x bitwired || true")).trim();
    return now !== "" && now !== pid && (await engineOf(context).jobs().catch(() => undefined)) ? true : undefined;
  });
  const result = await settle(context, 5_000);
  const isRight = result.wrong.length === 0 && result.jobs.length === 1;
  context.record.verify(LSU1.returned, { isMet: isRight, observed: `engine pid ${pid} killed; a new one answers\n${describe(result)}`, evidence: await context.evidence.step("step3-counts", app) });
  return isRight;
}

async function runLsu01(context: ScenarioContext): Promise<boolean> {
  await waitForMainWindow(await context.launchedApp(), 30_000);
  await stepAdded(context);
  await stepRemoved(context);
  return stepReturned(context);
}

export const LIST_COUNT_SCENARIOS: Scenario[] = [
  { id: "QA-LSU-01", title: "The sidebar's numbers follow the engine", checks: Object.values(LSU1), run: runLsu01 },
];
