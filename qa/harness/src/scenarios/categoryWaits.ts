import { chooseSection, openSettings } from "../app/settings.ts";
import { waitForMainWindow, type Machine } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addCategory, categoryLists, clickSettingsButton, fillCategorySheet } from "./steps/categorySheet.ts";
import { clickConfirmButton, waitForGone } from "./steps/dialogs.ts";
import { engineOf } from "./steps/jobs.ts";

const WAITS =
  "#424 (fixes #290), in its own words: \"In Settings → Categories, the Remove and Restore questions stay open while the engine is asked: Keep is off and Esc does nothing. A refusal that comes back is shown in the question and Keep works again. Pressing Remove or Restore again clears the old refusal first, so a repeated refusal is a new alert.\"";
const REMOVE = 'FEATURES §F-5.1 Confirmation dialogs, Remove category: "Remove {name}?" with **Keep** / **Remove**';
const RESTORE = 'FEATURES §F-5.1 Confirmation dialogs, Restore built-in categories: "Restore the built-in categories?" with **Keep** / **Restore**';
const SAYS = 'FEATURES §F-5.1 Settings, Categories: "A removal the engine refuses keeps its dialog open and says in it, as an alert, "{name} was not removed." and the same sentence about the category the engine named."';
const FOCUS = "FEATURES §F-5.1 Confirmation dialogs: the safe button is the default; issue #428 says that after a refusal the focus is on the page body, not on Keep";

const BUILTIN = "Documents, Archives, Audio, Video, Images, Programs, Disk images, Other";
/** A folder that exists when Films is added and is removed before the question is answered. */
const GONE = "/home/qa/Films-gone";
const REFUSAL = "Raw data was not removed. The folder of Films doesn't exist, or Bitwire can't write to it.";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });
const held = (button: string) => `with the engine held, 1 s after ${button}: one dialog is open, Keep is off and ${button} is off or busy; after Esc, a click outside the dialog and a second press of ${button}, the same one dialog is still open`;
const SET46 = {
  removeWaits: spec("1.1", [WAITS, REMOVE], held("Remove"), "S3"),
  removed: spec("1.2", [WAITS], "once the engine runs again the dialog closes within 10 s, Raw data is gone from Your categories, and categories.user is empty", "S2"),
  restoreWaits: spec("2.1", [WAITS, RESTORE], held("Restore"), "S3"),
  restored: spec("2.2", [WAITS], "once the engine runs again the dialog closes within 10 s and the built-in categories have Bitwire's names", "S2"),
  refused: spec("3.1", [WAITS, SAYS], `with another category's folder gone, Remove keeps the question open and shows "${REFUSAL}" in it, with Keep and Remove both usable`, "S2"),
  focus: spec("3.2", [FOCUS], "1 s after the refusal shows, the focus is on Keep", "S3"),
  again: spec("3.3", [WAITS, SAYS], "Remove pressed again shows the same refusal again; Keep then closes the question and Films and Raw data are both still listed", "S2"),
};

type Asking = { count: number; title: string; alert: string; buttons: { label: string; isOff: boolean; isBusy: boolean }[]; focus: string };

/** Runs in the Settings window: the confirmations on screen, and where the focus is. */
function readAsking(): Asking {
  const dialogs = [...document.querySelectorAll(".bw-confirm")];
  const dialog = dialogs[0];
  const active = document.activeElement;
  const isPage = active === document.body || active === null;
  return {
    count: dialogs.length,
    title: (dialog?.querySelector(".bw-confirm-title") as HTMLElement | null)?.innerText.trim() ?? "",
    alert: (dialog?.querySelector('[role="alert"]') as HTMLElement | null)?.innerText.trim() ?? "",
    buttons: [...(dialog?.querySelectorAll(".bw-confirm-buttons button") ?? [])].map((button) => ({
      label: (button as HTMLElement).innerText.trim(),
      isOff: (button as HTMLButtonElement).disabled || button.getAttribute("aria-disabled") === "true",
      isBusy: button.getAttribute("aria-busy") === "true",
    })),
    focus: isPage ? "the page body (no control has it)" : `${active.tagName.toLowerCase()} "${active instanceof HTMLElement ? active.innerText.trim() : ""}"`,
  };
}

const told = (asking: Asking) =>
  `dialogs: ${asking.count}${asking.count ? `; title: ${asking.title}; alert in it: ${asking.alert || "(none)"}; buttons: ${asking.buttons.map((button) => `${button.label}${button.isOff ? " (off)" : ""}${button.isBusy ? " (busy)" : ""}`).join(" / ")}` : ""}; focus: ${asking.focus}`;

/** The one running engine's pid in the guest; throws when there is none, so nothing else is ever held. */
async function enginePid(context: ScenarioContext): Promise<string> {
  const listed = await context.guest.exec("ps -C bitwired -o pid=,stat= || true");
  const running = listed.split("\n").map((line) => line.trim().split(/\s+/)).filter(([pid, state]) => /^[1-9]\d*$/.test(pid ?? "") && !(state ?? "Z").startsWith("Z"));
  if (running.length !== 1) throw new Error(`expected one running engine in the guest; ps printed: ${listed.trim() || "(nothing)"}`);
  return running[0]?.[0] ?? "";
}

/** Clicks the window's top-left corner, outside the dialog, through WebDriver's pointer; says what happened. */
const clickOutside = (machine: Machine) =>
  machine.app.browser.action("pointer").move({ x: 4, y: 4 }).down().up().perform().then(() => "clicked at (4, 4)", (error: Error) => `the click could not be made: ${error.message.slice(0, 80)}`);

/** Clicks the dialog's button that is not Keep, whatever it reads now; says what happened. */
async function pressAgain(machine: Machine): Promise<string> {
  for (const button of await machine.app.browser.$$(".bw-confirm-buttons button").getElements()) {
    const label = (await button.getText()).trim();
    if (label !== "Keep") return button.click().then(() => `clicked "${label}"`, (error: Error) => `"${label}" took no click: ${error.message.slice(0, 80)}`);
  }
  return "no button but Keep was there";
}

type Waiting = { isMet: boolean; observed: string; shots: string[] };

/** Presses `button` with the engine held, tries every way out, and lets the engine run again whatever happened. */
async function pressWhileHeld(context: ScenarioContext, machine: Machine, button: string): Promise<Waiting> {
  const { app } = machine;
  const pid = await enginePid(context);
  await context.guest.exec(`kill -STOP ${pid}`);
  try {
    await clickConfirmButton(app.browser, button);
    await app.browser.pause(1_000);
    const first = await app.browser.execute(readAsking);
    await press(machine.hypervisor, ["esc"]);
    const outside = await clickOutside(machine);
    const again = await pressAgain(machine);
    await app.browser.pause(1_000);
    const after = await app.browser.execute(readAsking);
    const pressed = first.buttons.find((found) => found.label !== "Keep");
    const isMet = first.count === 1 && first.buttons.some((found) => found.label === "Keep" && found.isOff) && (pressed?.isOff === true || pressed?.isBusy === true) && after.count === 1 && after.title === first.title;
    return { isMet, observed: `engine pid ${pid} held; 1 s after ${button}:\n${told(first)}\nafter Esc, a click outside (${outside}) and a second press (${again}):\n${told(after)}`, shots: await context.evidence.step(`held-${button.toLowerCase()}`, app) };
  } finally {
    await context.guest.exec(`kill -CONT ${pid}`);
  }
}

const userCategories = async (context: ScenarioContext) => JSON.stringify((await engineOf(context).settings())["categories.user"] ?? null);

/** After the engine runs again: the dialog gone, the person's list empty in the window and in the engine. */
async function settled(context: ScenarioContext, machine: Machine, label: string) {
  const { app } = machine;
  const isClosed = await waitForGone(app.browser, ".bw-confirm", 10_000).then(() => true, () => false);
  await waitFor("Your categories is empty", 5_000, async () => ((await categoryLists(app)).user.length === 0 ? true : undefined)).catch(() => undefined);
  const lists = await categoryLists(app);
  const stored = await userCategories(context);
  const asking = await app.browser.execute(readAsking);
  const isMet = isClosed && lists.user.length === 0 && (stored === "[]" || stored === "null");
  return { isMet, observed: `${told(asking)}\nYour categories: ${lists.user.map((item) => item.name).join(", ") || "none"}\ncategories.user in the engine: ${stored}`, shots: await context.evidence.step(label, app) };
}

const add = async (machine: Machine, name: string, folder: string) => {
  await fillCategorySheet(machine, { name, extensions: [name === "Raw data" ? "bin\n" : "mkv\n"], folder });
  await addCategory(machine, name, 5_000);
};

const ask = async (machine: Machine, button: string) => {
  await clickSettingsButton(machine.app, button);
  await machine.app.browser.$(".bw-confirm").waitForExist({ timeout: 5_000 });
};

/** Steps 1 and 2: each question with the engine held, then let run. */
async function stepsHeld(context: ScenarioContext, machine: Machine): Promise<boolean> {
  await add(machine, "Raw data", "");
  await ask(machine, "Remove Raw data");
  const removeWaits = await pressWhileHeld(context, machine, "Remove");
  context.record.verify(SET46.removeWaits, { isMet: removeWaits.isMet, observed: removeWaits.observed, evidence: removeWaits.shots });
  const removed = await settled(context, machine, "step1-removed");
  context.record.verify(SET46.removed, { isMet: removed.isMet, observed: removed.observed, evidence: removed.shots });
  await ask(machine, "Restore built-in categories");
  const restoreWaits = await pressWhileHeld(context, machine, "Restore");
  context.record.verify(SET46.restoreWaits, { isMet: restoreWaits.isMet, observed: restoreWaits.observed, evidence: restoreWaits.shots });
  const isClosed = await waitForGone(machine.app.browser, ".bw-confirm", 10_000).then(() => true, () => false);
  const builtin = (await categoryLists(machine.app)).builtin.map((item) => item.name).join(", ");
  const isRestored = isClosed && builtin === BUILTIN;
  context.record.verify(SET46.restored, { isMet: isRestored, observed: `dialog closed: ${isClosed ? "yes" : "no"}\nbuilt-in: ${builtin}`, evidence: await context.evidence.step("step2-restored", machine.app) });
  return removeWaits.isMet && removed.isMet && restoreWaits.isMet && isRestored;
}

/** Presses Remove on the open question and waits for an alert in it; resolves what the question shows 1 s after. */
async function pressRemove(machine: Machine): Promise<Asking> {
  await pressAgain(machine);
  await waitFor("an alert in the question", 10_000, async () => ((await machine.app.browser.execute(readAsking)).alert ? true : undefined)).catch(() => undefined);
  await machine.app.browser.pause(1_000);
  return machine.app.browser.execute(readAsking);
}

/** Step 3: another category's folder is gone, so the engine refuses the list and the removal with it. */
async function stepRefused(context: ScenarioContext, machine: Machine): Promise<boolean> {
  const { app } = machine;
  await context.guest.exec(`mkdir -p ${GONE}`);
  await add(machine, "Films", GONE);
  await add(machine, "Raw data", "");
  await context.guest.exec(`rmdir ${GONE}`);
  await ask(machine, "Remove Raw data");
  const first = await pressRemove(machine);
  const isOn = (asking: Asking) => asking.count === 1 && asking.buttons.length === 2 && asking.buttons.every((button) => !button.isOff);
  const isSaid = first.alert === REFUSAL && isOn(first);
  context.record.verify(SET46.refused, { isMet: isSaid, observed: told(first), evidence: await context.evidence.step("step3-refused", app) });
  context.record.verify(SET46.focus, { isMet: first.focus.startsWith('button "Keep"'), observed: `1 s after the refusal showed, focus: ${first.focus}\nissue #428 (known)`, evidence: [] });
  const second = await pressRemove(machine);
  await clickConfirmButton(app.browser, "Keep");
  const isClosed = await waitForGone(app.browser, ".bw-confirm", 5_000).then(() => true, () => false);
  const names = (await categoryLists(app)).user.map((item) => item.name).join(", ");
  const isKept = second.alert === REFUSAL && isOn(second) && isClosed && names === "Films, Raw data";
  context.record.verify(SET46.again, { isMet: isKept, observed: `after Remove again: ${told(second)}\nafter Keep: dialog closed: ${isClosed ? "yes" : "no"}; Your categories: ${names}\ncategories.user in the engine: ${await userCategories(context)}`, evidence: await context.evidence.step("step3-kept", app) });
  return isSaid && isKept;
}

async function runSet46(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const machine = { app, hypervisor: context.hypervisor };
  await waitForMainWindow(app, 30_000);
  await openSettings(machine, 10_000);
  await chooseSection(machine, "Categories", 5_000);
  const isHeldMet = await stepsHeld(context, machine);
  return (await stepRefused(context, machine)) && isHeldMet;
}

export const CATEGORY_WAIT_SCENARIOS: Scenario[] = [
  { id: "QA-SET-46", title: "Categories: the Remove and Restore questions while the engine is asked, and a refusal shown in the question", checks: Object.values(SET46), run: runSet46 },
];
