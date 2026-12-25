import { chooseSection, openSettings } from "../app/settings.ts";
import type { Machine } from "../app/screens.ts";
import { typeText } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { clickSettingsButton } from "./steps/categorySheet.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { engineOf, rowFor, waitForState } from "./steps/jobs.ts";
import { clickFlowButton, describeFlow, describeLanding, flowEnded, readFlow, readLanding, typeFolder, waitForStep, type Landing } from "./steps/welcome.ts";

const FLOW = "FEATURES §F-5.1 Welcome flow";
const AGAIN = `${FLOW}: "Run again, it starts from the current values and changes only what is changed in it. Run setup again opens the flow in the main window; Settings stays open behind it and shows what the flow saved. However a re-run ends, the main window returns to the view, selection, and search it had."`;
const RETURNS = `${FLOW}: "finishing a re-run returns to the view the person was on"`;
const ROW = 'FEATURES §F-5.1 Settings, General: "Run setup again | Button"';

const INTRO = "Welcome to Bitwire";
const FOLDER = "Where should downloads go?";
const BUTTON = "Run setup again";
const ELSEWHERE = "/home/qa/Elsewhere";
const FILE = "small.bin";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });
const WEL13 = {
  opens: spec("1.1", [AGAIN, ROW], `with the main window on Completed, searching "small", ${FILE} selected: Run setup again in Settings → General shows the flow's first step in the main window, and the Settings window is still open`, "S2"),
  current: spec("1.2", [AGAIN], "its folder step starts from the current folder, /home/qa/Downloads, with sorting off", "S3"),
  returns: spec("2.1", [AGAIN, RETURNS], `Done with ${ELSEWHERE} typed returns the main window to Completed, searching "small", with ${FILE} selected, and storage.default_dir is ${ELSEWHERE}`, "S2"),
  shown: spec("2.2", [AGAIN], `the Settings window, left open, shows ${ELSEWHERE} in General without being reopened`, "S3"),
  skipped: spec("3.1", [AGAIN], `run again and left by Skip setup on the first step, the main window returns to the same view, search and selection, and storage.default_dir is still ${ELSEWHERE}`, "S2"),
};

type Windows = { main: string; settings: string };

const isSame = (landing: Landing) => landing.title === "Completed" && landing.search === "small" && landing.selected.join() === FILE;
const folderStored = async (context: ScenarioContext) => String((await engineOf(context).settings())["storage.default_dir"]);

/** The first run is left by Skip setup, one download is made, and the main window is put on a view, a search and a selection. */
async function prepare(context: ScenarioContext, machine: Machine): Promise<void> {
  const { app } = machine;
  await waitForStep(app, INTRO, 30_000);
  await clickFlowButton(app, "Skip setup");
  await flowEnded(app, 30_000);
  await addThroughDialog(context, [fixtureUrl("FX-SMALL")], "prepare");
  await waitForState(context, FILE, "complete", 30_000);
  await app.browser.$('//*[contains(concat(" ",normalize-space(@class)," ")," sidebar-item ")][.//*[normalize-space(.)="Completed"]]').click();
  await app.browser.$(".search-input").click();
  await typeText(machine.hypervisor, "small");
  await rowFor(app, FILE).click();
  await waitFor("the row selected", 5_000, async () => (isSame(await readLanding(app)) ? true : undefined)).catch(() => undefined);
}

/** Presses Run setup again in the Settings window and points WebDriver back at the main window. */
async function runAgain(machine: Machine, windows: Windows): Promise<void> {
  await machine.app.browser.switchToWindow(windows.settings);
  await clickSettingsButton(machine.app, BUTTON);
  await machine.app.browser.switchToWindow(windows.main);
}

/** What the main window shows once the flow is gone, with the stored folder. */
async function back(context: ScenarioContext, machine: Machine, label: string) {
  const isEnded = await flowEnded(machine.app, 15_000);
  // The list loads again after the flow ("Searching…"): it is read once it is as before, or as it is after 10 s.
  const landing = await waitFor("the list as before", 10_000, async () => {
    const now = await readLanding(machine.app);
    return isSame(now) ? now : undefined;
  }).catch(() => readLanding(machine.app));
  const folder = await folderStored(context);
  return { landing, folder, isSame: isEnded && isSame(landing), observed: `flow ended: ${isEnded ? "yes" : "no"}\n${describeLanding(landing)}\nstorage.default_dir: ${folder}`, shots: await context.evidence.step(label, machine.app) };
}

/** Steps 1 and 2: the re-run opens from Settings, starts from the current values, and Done returns to where the window was. */
async function stepDone(context: ScenarioContext, machine: Machine, windows: Windows): Promise<boolean> {
  const { app } = machine;
  const before = await readLanding(app);
  await runAgain(machine, windows);
  const intro = await waitForStep(app, INTRO, 10_000).catch(() => readFlow(app));
  const handles = await app.browser.getWindowHandles();
  const isOpen = isSame(before) && intro.isShown && intro.title === INTRO && handles.includes(windows.settings);
  context.record.verify(WEL13.opens, { isMet: isOpen, observed: `before: ${describeLanding(before)}\nafter ${BUTTON}: ${describeFlow(intro)}\nwindows open: ${handles.length}; the Settings window among them: ${handles.includes(windows.settings) ? "yes" : "no"}`, evidence: await context.evidence.step("step1-again", app) });
  await clickFlowButton(app, "Get started");
  const step = await waitForStep(app, FOLDER, 10_000);
  const isCurrent = step.folder === "/home/qa/Downloads" && step.isSortingOn === false;
  context.record.verify(WEL13.current, { isMet: isCurrent, observed: describeFlow(step), evidence: [] });
  await typeFolder(machine, ELSEWHERE);
  await clickFlowButton(app, "Done");
  const done = await back(context, machine, "step2-done");
  const isReturned = done.isSame && done.folder === ELSEWHERE;
  context.record.verify(WEL13.returns, { isMet: isReturned, observed: done.observed, evidence: done.shots });
  return isOpen && isCurrent && isReturned;
}

/**
 * Step 2's second check: the Settings window left open shows the folder the flow saved. Its picture is the screen's:
 * behind the main window it answers no WebDriver screenshot.
 */
async function stepSettings(context: ScenarioContext, machine: Machine, windows: Windows): Promise<boolean> {
  const { app } = machine;
  await app.browser.switchToWindow(windows.settings);
  const text = await waitFor("the folder in Settings", 5_000, async () => {
    const values = await app.browser.execute(() => [...document.querySelectorAll<HTMLInputElement>('main input[type="text"]')].map((field) => field.value));
    return values.includes("/home/qa/Elsewhere") ? values.join(" | ") : undefined;
  }).catch(() => app.browser.execute(() => [...document.querySelectorAll<HTMLInputElement>('main input[type="text"]')].map((field) => field.value).join(" | ")));
  const isShown = text.split(" | ").includes(ELSEWHERE);
  context.record.verify(WEL13.shown, { isMet: isShown, observed: `text fields in Settings → General: ${text}`, evidence: await context.evidence.step("step2-settings") });
  await app.browser.switchToWindow(windows.main);
  return isShown;
}

async function runWel13(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const machine = { app, hypervisor: context.hypervisor };
  await context.guest.exec(`mkdir -p ${ELSEWHERE}`);
  await prepare(context, machine);
  const main = await openSettings(machine, 10_000);
  await chooseSection(machine, "General", 5_000);
  const windows = { main, settings: await app.browser.getWindowHandle() };
  await app.browser.switchToWindow(main);
  const isDone = await stepDone(context, machine, windows);
  const isShown = await stepSettings(context, machine, windows);
  await runAgain(machine, windows);
  await waitForStep(app, INTRO, 10_000);
  await clickFlowButton(app, "Skip setup");
  const skipped = await back(context, machine, "step3-skipped");
  const isSkipped = skipped.isSame && skipped.folder === ELSEWHERE;
  context.record.verify(WEL13.skipped, { isMet: isSkipped, observed: skipped.observed, evidence: skipped.shots });
  return isDone && isShown && isSkipped;
}

export const WELCOME_AGAIN_SCENARIOS: Scenario[] = [
  { id: "QA-WEL-13", title: "Run setup again from Settings, and where the main window returns", checks: Object.values(WEL13), isAboutWelcome: true, run: runWel13 },
];
