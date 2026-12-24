import { waitForMainWindow } from "../app/screens.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import { fixtureUrl } from "./steps/files.ts";
import { openFilesWindow, SESSION, TITLE_BAR_POINT } from "./steps/launcher.ts";
import { raiseLines } from "./steps/raiseLog.ts";

const OPEN = "Architect (2026-12-24, through Lead B): `--open <link>` must reach the add flow whether the window is in front or behind";
const APP12: Record<"reached", CheckSpec> = {
  reached: { id: "1.1", docRefs: [OPEN], expected: "with Bitwire running behind a Files window, a second start with --open and FX-SMALL's link shows the add dialog holding that link within 10 s, in the main window or a window of its own", severityIfFail: "S2" },
};

type Views = { handles: number; texts: string[] };

/** Every web view the app has, with the start of its text. Leaves WebDriver on the first. */
async function views(context: ScenarioContext): Promise<Views> {
  const app = await context.launchedApp();
  const handles = await app.browser.getWindowHandles();
  const texts: string[] = [];
  for (const handle of handles) {
    await app.browser.switchToWindow(handle);
    texts.push((await app.browser.execute(() => `${document.title} | dialogs: ${document.querySelectorAll('[role="dialog"]').length} | ${document.body.innerText.replace(/\s+/g, " ")}`)).slice(0, 700));
  }
  if (handles[0]) await app.browser.switchToWindow(handles[0]);
  return { handles: handles.length, texts };
}

const hasLink = (seen: Views) => seen.texts.some((text) => text.includes("small.bin"));
const describe = (label: string, seen: Views) => `${label}: ${seen.handles} window(s)\n${seen.texts.map((text, index) => `  [${index}] ${text}`).join("\n")}`;

async function runApp12(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  const before = await views(context);
  await openFilesWindow(context);
  await waitFor("the main window loses the keyboard focus", 20_000, async () => ((await app.browser.execute(() => document.hasFocus())) ? undefined : true));
  await context.guest.exec(`${SESSION} timeout 20 /home/qa/app/bitwire-desktop --open ${fixtureUrl("FX-SMALL")} >/tmp/qa-second-start.txt 2>&1; echo "exit $?" >> /tmp/qa-second-start.txt`);
  let behind = await views(context);
  await waitFor("a view shows the link", 10_000, async () => ((behind = await views(context)), hasLink(behind) ? true : undefined)).catch(() => undefined);
  const shots = await context.evidence.step("step1-behind", app);
  await context.hypervisor.click(TITLE_BAR_POINT);
  await new Promise((resolve) => setTimeout(resolve, 3_000));
  const front = await views(context);
  shots.push(...(await context.evidence.step("step1-brought-forward", app)));
  const second = (await context.guest.exec("cat /tmp/qa-second-start.txt")).trim();
  const requests = context.fixtures.requestsFor(fixtureById("FX-SMALL").path).length;
  const lines = (await raiseLines(context)).join("\n") || "(none; a build without #251 writes none)";
  const observed = `the app was started by tauri-driver over SSH (no launcher, no terminal window)\n${describe("before", before)}\n${describe("10 s after --open, Bitwire behind Files", behind)}\n${describe("after a click on Bitwire's title bar", front)}\nsecond start's own output: ${second}\nrequests the fixture server saw for the link: ${requests}\nwindow.raise lines:\n${lines}`;
  context.record.verify(APP12.reached, { isMet: hasLink(behind), observed, evidence: shots });
  return hasLink(behind);
}

export const OPEN_BEHIND_SCENARIOS: Scenario[] = [
  { id: "QA-APP-12", title: "A link opened while Bitwire is behind reaches the add dialog", checks: Object.values(APP12), run: runApp12 },
];
