import { waitForMainWindow } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { fixtureUrl } from "./steps/files.ts";
import { openFilesWindow, SESSION, TITLE_BAR_POINT } from "./steps/launcher.ts";
import { raiseLines } from "./steps/raiseLog.ts";

const OPENED = 'FEATURES §F-1.3 and `apps/desktop/src/opened.rs` (Lead B, 2026-12-24): what the system hands the app to open (a link, a file, a links list) becomes text for the add dialog. Whether a second start carrying one is specified is with the Architect; these checks record what happens.';
const FILE = "/home/qa/qa-notes.bin";

type Case = { key: string; id: string; argument: string; shows: string; isBehind: boolean };
const CASES: Case[] = [
  { key: "linkBehind", id: "1.1", argument: fixtureUrl("FX-SMALL"), shows: "small.bin", isBehind: true },
  { key: "linkFront", id: "1.2", argument: fixtureUrl("FX-SMALL"), shows: "small.bin", isBehind: false },
  { key: "fileBehind", id: "2.1", argument: FILE, shows: "qa-notes.bin", isBehind: true },
  { key: "fileFront", id: "2.2", argument: FILE, shows: "qa-notes.bin", isBehind: false },
];
const specFor = (item: Case): CheckSpec => ({
  id: item.id,
  docRefs: [OPENED],
  expected: `with Bitwire running ${item.isBehind ? "behind a Files window" : "in front"}, a second start with the argument ${item.argument} shows the add dialog holding ${item.shows} within 10 s, in the main window or a window of its own`,
  severityIfFail: "S2",
});
const APP12 = Object.fromEntries(CASES.map((item) => [item.key, specFor(item)]));

type Views = { handles: number; texts: string[] };

/** Every web view the app has, with its dialog count and the start of its text. Leaves WebDriver on the first. */
async function views(context: ScenarioContext): Promise<Views> {
  const app = await context.launchedApp();
  const handles = await app.browser.getWindowHandles();
  const texts: string[] = [];
  for (const handle of handles) {
    await app.browser.switchToWindow(handle);
    texts.push((await app.browser.execute(() => `${document.title} | dialogs: ${document.querySelectorAll('[role="dialog"]').length} | focus: ${document.hasFocus()} | ${document.body.innerText.replace(/\s+/g, " ")}`)).slice(0, 500));
  }
  if (handles[0]) await app.browser.switchToWindow(handles[0]);
  return { handles: handles.length, texts };
}

const describe = (label: string, seen: Views) => `${label}: ${seen.handles} window(s)\n${seen.texts.map((text, index) => `  [${index}] ${text}`).join("\n")}`;

/** Puts Bitwire in front with a real click on its title bar, or behind a new Files window. */
async function arrange(context: ScenarioContext, isBehind: boolean): Promise<void> {
  const app = await context.launchedApp();
  const hasFocus = () => app.browser.execute(() => document.hasFocus());
  await context.hypervisor.click(TITLE_BAR_POINT);
  await waitFor("the main window has the keyboard focus", 10_000, async () => ((await hasFocus()) ? true : undefined));
  await press(context.hypervisor, ["esc"]);
  if (!isBehind) return;
  await openFilesWindow(context);
  await waitFor("the main window loses the keyboard focus", 20_000, async () => ((await hasFocus()) ? undefined : true));
}

async function runCase(context: ScenarioContext, item: Case): Promise<boolean> {
  const app = await context.launchedApp();
  await arrange(context, item.isBehind);
  const linesBefore = (await raiseLines(context)).length;
  context.fixtures.reset();
  await context.guest.exec(`${SESSION} timeout 20 /home/qa/app/bitwire-desktop ${item.argument} >/tmp/qa-second-start.txt 2>&1; echo "exit $?" >> /tmp/qa-second-start.txt`);
  let after = await views(context);
  const isShown = (seen: Views) => seen.texts.some((text) => text.includes(item.shows));
  await waitFor("a view shows the argument", 10_000, async () => ((after = await views(context)), isShown(after) ? true : undefined)).catch(() => undefined);
  const shots = await context.evidence.step(`case-${item.id}`, app);
  const second = (await context.guest.exec("cat /tmp/qa-second-start.txt")).trim().replaceAll("\n", " / ");
  const lines = (await raiseLines(context)).slice(linesBefore).join("\n") || "(none)";
  const observed = `the app was started by tauri-driver over SSH; the second start ran from a shell over SSH\n${describe("10 s after the second start", after)}\nsecond start's own output: ${second}\nrequests the fixture server saw: ${context.fixtures.records.length}\nwindow.raise lines from this start:\n${lines}`;
  context.record.verify(APP12[item.key] as CheckSpec, { isMet: isShown(after), observed, evidence: shots });
  return isShown(after);
}

async function runApp12(context: ScenarioContext): Promise<boolean> {
  await waitForMainWindow(await context.launchedApp(), 30_000);
  await context.guest.exec(`head -c 2048 /dev/urandom > ${FILE}`);
  const results: boolean[] = [];
  for (const item of CASES) results.push(await runCase(context, item));
  return results.every(Boolean);
}

export const OPEN_BEHIND_SCENARIOS: Scenario[] = [
  { id: "QA-APP-12", title: "A link or file handed to a second start reaches the add dialog", checks: Object.values(APP12), run: runApp12 },
];
