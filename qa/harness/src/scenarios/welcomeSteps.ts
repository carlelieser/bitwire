import type { Machine } from "../app/screens.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { engineOf } from "./steps/jobs.ts";
import { clickFlowButton, describeFlow, describeLanding, flowEnded, readFlow, readLanding, typeFolder, waitForStep, type FlowView } from "./steps/welcome.ts";

const FLOW = "FEATURES §F-5.1 Welcome flow";
const SHOWN = `${FLOW}: "Shown on first launch, before the main window's content."`;
const TEXTS = `${FLOW}, Step texts: 1: "Welcome to Bitwire", "Downloads that resume, run on schedule, and keep going when the window is closed.", **Get started**, **Skip setup**. 2: "Where should downloads go?", with Settings → General's folder row and sorting switch. … Buttons **Back**, **Skip**, **Skip setup**, **Continue**, and **Done** on the last step.`;
const COUNT = `${FLOW}: "Each step shows "Step {n} of {m}" under its title. {m} counts the steps that are built. Focus moves to the step's title when it opens"`;
const DEFAULTS = `${FLOW}, step table: "2. Download folder | Folder picker; option to sort into category subfolders (F-3.3) | OS Downloads folder; sorting off"`;
const APPLY = `${FLOW}: "A step's choices apply when **Continue** (or **Done**, on the last step) is pressed; **Skip** leaves its settings as they were when the step opened, **Back** returns without applying them, and **Skip setup** skips every remaining step, so on a first run each keeps its default."`;
const LANDS = `${FLOW}: "Finishing the first run lands on the **All** view with its first-run empty state"; Empty states: "All (no jobs ever) | No downloads yet"`;
const ONCE = `${FLOW}, Accept: "the flow does not appear on the second launch"`;
const REFUSED = `${FLOW}: "Only a refusal about the download folder shows under the folder field, never in the alert, and focus moves to the field … it reads "Choose a folder that exists and that Bitwire can save to."; a path that is not full reads "Enter a full folder path." … **Continue** and **Done** wait while a field holds text that fails its check, or the folder the engine refused"`;

const INTRO = "Welcome to Bitwire";
const LEAD = "Downloads that resume, run on schedule, and keep going when the window is closed.";
const FOLDER = "Where should downloads go?";
const NO_FOLDER = "Choose a folder that exists and that Bitwire can save to.";
const ELSEWHERE = "/home/qa/Elsewhere";
const MISSING = "/home/qa/NoSuchFolder";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });

const WEL10 = {
  intro: spec("1.1", [SHOWN, TEXTS, COUNT], `the first screen is the flow: "${INTRO}", its one-line description, "Step 1 of 2", Get started and Skip setup, with no sidebar item or download row beside it and the focus on the title`, "S2"),
  folder: spec("2.1", [TEXTS, COUNT, DEFAULTS], `Get started shows "${FOLDER}", "Step 2 of 2", the folder /home/qa/Downloads, sorting off, and Back, Skip setup, Skip and Done`, "S2"),
  lands: spec("3.1", [LANDS], "Done lands on All with No downloads yet", "S2"),
  kept: spec("3.2", [DEFAULTS, APPLY], "storage.default_dir is /home/qa/Downloads, storage.sort_by_category is false, and welcome.version is 1", "S2"),
  once: spec("4.1", [ONCE], "closed and started again, the app shows the main window and no flow", "S1"),
};

const WEL11 = {
  relative: spec("1.1", [REFUSED], 'with the folder "clips" typed, "Enter a full folder path." shows under the field and Done is off', "S3"),
  missing: spec("1.2", [REFUSED], `with ${MISSING} typed, Done either stays off with "${NO_FOLDER}" under the field, or is pressed and the engine's refusal shows that sentence under the field with the focus in it; the flow stays on the step and no alert shows`, "S2"),
  chosen: spec("2.1", [APPLY, LANDS], `with ${ELSEWHERE} typed and sorting turned on, Done lands on All, and storage.default_dir is ${ELSEWHERE} and storage.sort_by_category is true`, "S1"),
};

const WEL12 = {
  back: spec("1.1", [APPLY], `Back from step 2, with ${ELSEWHERE} typed, returns to step 1 and storage.default_dir is still /home/qa/Downloads`, "S3"),
  skipped: spec("2.1", [APPLY, LANDS], `Skip setup on step 2, with ${ELSEWHERE} typed and not applied, lands on All; storage.default_dir is still /home/qa/Downloads, sorting is false and welcome.version is 1`, "S2"),
  once: spec("3.1", [ONCE], "closed and started again, the app shows the main window and no flow", "S1"),
};

type Stored = { folder: unknown; isSorting: unknown; version: unknown };

async function stored(context: ScenarioContext): Promise<Stored> {
  const settings = await engineOf(context).settings();
  return { folder: settings["storage.default_dir"], isSorting: settings["storage.sort_by_category"], version: settings["welcome.version"] };
}
const describeStored = (now: Stored) => `storage.default_dir: ${String(now.folder)}; storage.sort_by_category: ${String(now.isSorting)}; welcome.version: ${String(now.version)}`;

const hasButtons = (flow: FlowView, labels: string[]) => JSON.stringify(flow.buttons.map((button) => button.label).sort()) === JSON.stringify([...labels].sort());
const isOff = (flow: FlowView, label: string) => flow.buttons.some((button) => button.label === label && button.isOff);

async function start(context: ScenarioContext): Promise<{ machine: Machine; intro: FlowView }> {
  const app = await context.launchedApp();
  return { machine: { app, hypervisor: context.hypervisor }, intro: await waitForStep(app, INTRO, 30_000) };
}

/** Closes the app, starts it again, and records whether the flow shows. */
async function startAgain(context: ScenarioContext, check: CheckSpec): Promise<boolean> {
  await context.closeApp();
  await context.guest.exec("pkill -x bitwired || true");
  const app = await context.launchedApp();
  const isWindow = await flowEnded(app, 30_000);
  const flow = await readFlow(app);
  context.record.verify(check, { isMet: isWindow && !flow.isShown, observed: `${describeFlow(flow)}\n${describeStored(await stored(context))}`, evidence: await context.evidence.step("second-start", app) });
  return isWindow && !flow.isShown;
}

async function landed(context: ScenarioContext, machine: Machine, label: string) {
  const isEnded = await flowEnded(machine.app, 15_000);
  // The list is read once it shows its empty state or a row; an All view that shows neither within 10 s is read as it is.
  const landing = await waitFor("the list's content", 10_000, async () => {
    const now = await readLanding(machine.app);
    return now.empty !== "" || now.rows.length > 0 ? now : undefined;
  }).catch(() => readLanding(machine.app));
  const now = await stored(context);
  const isOnAll = isEnded && landing.title === "All" && landing.empty.startsWith("No downloads yet");
  return { isOnAll, now, observed: `flow ended: ${isEnded ? "yes" : "no"}\n${describeLanding(landing)}\n${describeStored(now)}`, shots: await context.evidence.step(label, machine.app) };
}

async function runWel10(context: ScenarioContext): Promise<boolean> {
  const { machine, intro } = await start(context);
  const { app } = machine;
  const isIntro = intro.isShown && intro.text.includes(LEAD) && intro.progress === "Step 1 of 2" && hasButtons(intro, ["Get started", "Skip setup"]) && !intro.hasWindowContent && intro.focus.startsWith("h1#welcome-title");
  context.record.verify(WEL10.intro, { isMet: isIntro, observed: `${describeFlow(intro)}\ntext: ${intro.text}`, evidence: await context.evidence.step("step1-intro", app) });
  await clickFlowButton(app, "Get started");
  const folder = await waitForStep(app, FOLDER, 10_000);
  const isFolder = folder.title === FOLDER && folder.progress === "Step 2 of 2" && folder.folder === "/home/qa/Downloads" && folder.isSortingOn === false && hasButtons(folder, ["Back", "Skip setup", "Skip", "Done"]);
  context.record.verify(WEL10.folder, { isMet: isFolder, observed: describeFlow(folder), evidence: await context.evidence.step("step2-folder", app) });
  await clickFlowButton(app, "Done");
  const end = await landed(context, machine, "step3-done");
  context.record.verify(WEL10.lands, { isMet: end.isOnAll, observed: end.observed, evidence: end.shots });
  const isKept = end.now.folder === "/home/qa/Downloads" && end.now.isSorting === false && end.now.version === 1;
  context.record.verify(WEL10.kept, { isMet: isKept, observed: describeStored(end.now), evidence: [] });
  return (await startAgain(context, WEL10.once)) && isIntro && isFolder && end.isOnAll && isKept;
}

/** Step 1 of QA-WEL-11: a path that is not full, then a folder that does not exist. */
async function stepRefusals(context: ScenarioContext, machine: Machine): Promise<void> {
  const { app } = machine;
  await typeFolder(machine, "clips");
  const relative = await readFlow(app);
  context.record.verify(WEL11.relative, { isMet: relative.folderMessage === "Enter a full folder path." && isOff(relative, "Done"), observed: describeFlow(relative), evidence: await context.evidence.step("step1-relative", app) });
  await typeFolder(machine, MISSING);
  const typed = await readFlow(app);
  if (!isOff(typed, "Done")) await clickFlowButton(app, "Done");
  await app.browser.pause(2_000);
  const missing = await readFlow(app);
  const isRefused = missing.isShown && missing.title === FOLDER && missing.folderMessage === NO_FOLDER && missing.alert === "" && (isOff(typed, "Done") || missing.focus.startsWith("input"));
  context.record.verify(WEL11.missing, { isMet: isRefused, observed: `after typing: ${describeFlow(typed)}\n${isOff(typed, "Done") ? "Done was off, so it was not pressed" : "2 s after Done"}: ${describeFlow(missing)}\n${describeStored(await stored(context))}`, evidence: await context.evidence.step("step1-missing", app) });
}

async function runWel11(context: ScenarioContext): Promise<boolean> {
  await context.guest.exec(`mkdir -p ${ELSEWHERE}`);
  const { machine } = await start(context);
  const { app } = machine;
  await clickFlowButton(app, "Get started");
  await waitForStep(app, FOLDER, 10_000);
  await stepRefusals(context, machine);
  await typeFolder(machine, ELSEWHERE);
  await app.browser.$(".welcome .bw-switch-track").click();
  await app.browser.pause(500);
  const before = await context.evidence.step("step2-chosen", app);
  await clickFlowButton(app, "Done");
  const end = await landed(context, machine, "step2-done");
  const isChosen = end.isOnAll && end.now.folder === ELSEWHERE && end.now.isSorting === true;
  context.record.verify(WEL11.chosen, { isMet: isChosen, observed: end.observed, evidence: [...before, ...end.shots] });
  return isChosen;
}

async function runWel12(context: ScenarioContext): Promise<boolean> {
  await context.guest.exec(`mkdir -p ${ELSEWHERE}`);
  const { machine } = await start(context);
  const { app } = machine;
  await clickFlowButton(app, "Get started");
  await waitForStep(app, FOLDER, 10_000);
  await typeFolder(machine, ELSEWHERE);
  await clickFlowButton(app, "Back");
  const back = await waitForStep(app, INTRO, 5_000);
  const atBack = await stored(context);
  context.record.verify(WEL12.back, { isMet: back.title === INTRO && atBack.folder === "/home/qa/Downloads", observed: `${describeFlow(back)}\n${describeStored(atBack)}`, evidence: await context.evidence.step("step1-back", app) });
  await clickFlowButton(app, "Get started");
  const again = await waitForStep(app, FOLDER, 10_000);
  await typeFolder(machine, ELSEWHERE);
  await clickFlowButton(app, "Skip setup");
  const end = await landed(context, machine, "step2-skipped");
  const isSkipped = end.isOnAll && end.now.folder === "/home/qa/Downloads" && end.now.isSorting === false && end.now.version === 1;
  context.record.verify(WEL12.skipped, { isMet: isSkipped, observed: `back on step 2 the folder field read: ${again.folder} (recorded, not judged)\n${end.observed}`, evidence: end.shots });
  return (await startAgain(context, WEL12.once)) && isSkipped;
}

export const WELCOME_STEP_SCENARIOS: Scenario[] = [
  { id: "QA-WEL-10", title: "Walk every built step and keep the defaults", checks: Object.values(WEL10), isAboutWelcome: true, run: runWel10 },
  { id: "QA-WEL-11", title: "Choose a folder and sorting in the flow, and folders it refuses", checks: Object.values(WEL11), isAboutWelcome: true, run: runWel11 },
  { id: "QA-WEL-12", title: "Back and Skip setup part-way through", checks: Object.values(WEL12), isAboutWelcome: true, run: runWel12 },
];
