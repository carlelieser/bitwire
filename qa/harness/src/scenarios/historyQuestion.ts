import type { Machine } from "../app/screens.ts";
import { press, typeText } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { COUNT_FIELD, describe, enterCount, KEY, prepare, see } from "./history.ts";
import { clickConfirmButton, waitForGone } from "./steps/dialogs.ts";
import { engineOf } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const DOWNLOADS = "FEATURES §F-5.1 Settings, Downloads, Keep history";
const SAVED = `${DOWNLOADS}: "the number is saved on \`Enter\` or when the field loses focus, never per arrow step or click of its + and − buttons, which put the focus in the field; \`Esc\` restores the saved value."`;
const ASKS = `${DOWNLOADS}: "a value that would remove downloads now asks first (Confirmation dialogs)"`;
const KEEPS = `${DOWNLOADS}: "**Keep current setting** closes it and restores the saved value"`;
const TITLE = 'FEATURES §F-5.1 Confirmation dialogs, Keep history: "Remove all but the last download from history?"';

const P101 = "P-101 (Product, answering QA-QB10; the FEATURES and DESIGN sentences land with the fix, issue #380)";
const WAITING = `${P101}: "While the change waits, the pressed Remove from history keeps the focus, reads \"Removing…\", is marked busy, and can't be pressed again. Keep current setting is off."`;
const TYPED_AHEAD = `${P101}: "Every confirmation in Bitwire takes no key but Esc in its first 250 ms, so the safe button keeps the focus."`;
const SHOWN = `${P101}: "The field shows the number asked about (1). The + or − press that left the field commits what was typed without stepping it."`;

const ASKED = "Remove all but the last download from history?";

const SET45 = {
  step: spec("1.1", [SAVED], "a click on + shows 6 with the focus in the number field (Downloads to keep), no dialog, and history.retention is still 5 items 1 s later", "S3"),
  left: spec("1.2", [SAVED], "leaving the field with Tab saves it: history.retention is 6 items within 1 s", "S3"),
  restored: spec("2.1", [SAVED], "after typing 9 without Enter, Esc shows 6 again and history.retention is still 6 items", "S3"),
  once: spec("3.1", [ASKS, TITLE], "1, Enter and Tab at once ask once: one dialog, titled for the last download; history.retention is still 6 items", "S2"),
  safe: spec("3.2", [TYPED_AHEAD], "after 1, Enter and Tab at once, the focus is on Keep current setting", "S3"),
  kept: spec("4.1", [KEEPS], "Keep current setting closes the dialog; the field shows 6 and history.retention is 6 items", "S2"),
  typed: spec("5.1", [SAVED, ASKS, TITLE], "1 typed and then a click on + leaves the field, so the typed 1 is asked about: one dialog, titled for the last download, still open 1 s later, and history.retention is still 6 items", "S2"),
  shown: spec("5.2", [SHOWN], "behind that question the field shows 1", "S3"),
  waits: spec("6.1", [WAITING], "1 s after Remove from history, with the engine held: the pressed button has the focus, reads Removing… and is off, Keep current setting is off, and Esc leaves the dialog open", "S3"),
  removed: spec("6.2", [ASKS], "Remove from history pressed while the engine is held: once the engine runs again the dialog is closed, history.retention is 1 item and one download is listed", "S1"),
};

type Asking = { count: number; title: string; alert: string; buttons: { label: string; isOff: boolean }[]; focus: string };

/** Runs in the Settings window: the Keep history questions on screen, and where the focus is. */
function readAsking(): Asking {
  const dialogs = [...document.querySelectorAll(".bw-confirm")];
  const dialog = dialogs[0];
  const active = document.activeElement;
  const isPage = active === document.body || active === null;
  const label = active instanceof HTMLElement && !isPage ? active.getAttribute("aria-label") ?? active.innerText.trim() : "";
  return {
    count: dialogs.length,
    title: (dialog?.querySelector(".bw-confirm-title") as HTMLElement | null)?.innerText.trim() ?? "",
    alert: (dialog?.querySelector('[role="alert"]') as HTMLElement | null)?.innerText.trim() ?? "",
    buttons: [...(dialog?.querySelectorAll(".bw-confirm-buttons button") ?? [])].map((button) => ({ label: (button as HTMLElement).innerText.trim(), isOff: (button as HTMLButtonElement).disabled })),
    focus: isPage ? "the page body (no control has it)" : `${active.tagName.toLowerCase()} "${label}"${active instanceof HTMLInputElement ? ` (value ${active.value})` : ""}`,
  };
}

const told = (asking: Asking) =>
  `dialogs: ${asking.count}${asking.count ? `; title: ${asking.title}; alert in it: ${asking.alert || "(none)"}; buttons: ${asking.buttons.map((button) => `${button.label}${button.isOff ? " (off)" : ""}`).join(" / ")}` : ""}\nfocus: ${asking.focus}`;

const isFieldFocused = (asking: Asking) => asking.focus.startsWith('input "Downloads to keep"');

async function look(context: ScenarioContext, machine: Machine) {
  const asking = await machine.app.browser.execute(readAsking);
  const seen = await see(context);
  return { asking, seen, text: `${told(asking)}\n${describe(seen)}` };
}

const retentionIs = (context: ScenarioContext, value: string, boundMs: number) =>
  waitFor(`history.retention is ${value}`, boundMs, async () => ((await engineOf(context).settings())[KEY] === value ? true : undefined)).catch(() => false);

/** Types over the number field on the real keyboard, without Enter. */
async function typeCount(machine: Machine, count: string): Promise<void> {
  await machine.app.browser.$(COUNT_FIELD).click();
  await press(machine.hypervisor, ["ctrl", "a"]);
  await typeText(machine.hypervisor, count);
}

/** Step 0: Items… and 5, which removes nothing with two downloads, so nothing asks. */
async function saveFive(context: ScenarioContext, machine: Machine): Promise<void> {
  const { app } = machine;
  await app.browser.$(".setting-keep .bw-select").click();
  await app.browser.$('//*[@role="option"][normalize-space(.)="Items…"]').click();
  await waitFor("a number field", 5_000, async () => ((await app.browser.$(COUNT_FIELD).isExisting()) ? true : undefined));
  await enterCount(machine, "5");
  if (!(await retentionIs(context, "5 items", 5_000))) throw new Error("setup: history.retention did not become 5 items");
}

async function stepsSaving(context: ScenarioContext, machine: Machine): Promise<void> {
  const { app } = machine;
  await app.browser.$('.setting-keep button[aria-label^="Increase"]').click();
  await app.browser.pause(1_000);
  const stepped = await look(context, machine);
  context.record.verify(SET45.step, { isMet: stepped.seen.number === "6" && isFieldFocused(stepped.asking) && stepped.asking.count === 0 && stepped.seen.retention === "5 items", observed: stepped.text, evidence: await context.evidence.step("step1-plus", app) });
  await press(machine.hypervisor, ["tab"]);
  await retentionIs(context, "6 items", 1_000);
  const left = await look(context, machine);
  context.record.verify(SET45.left, { isMet: left.seen.retention === "6 items" && left.asking.count === 0, observed: left.text, evidence: await context.evidence.step("step1-left", app) });
  await typeCount(machine, "9");
  const typed = (await see(context)).number;
  await press(machine.hypervisor, ["esc"]);
  await app.browser.pause(1_000);
  const restored = await look(context, machine);
  context.record.verify(SET45.restored, { isMet: typed === "9" && restored.seen.number === "6" && restored.seen.retention === "6 items", observed: `before Esc the field showed "${typed}"\n${restored.text}`, evidence: await context.evidence.step("step2-esc", app) });
}

async function stepsAsking(context: ScenarioContext, machine: Machine): Promise<void> {
  const { app } = machine;
  await typeCount(machine, "1");
  await press(machine.hypervisor, ["ret"]);
  await press(machine.hypervisor, ["tab"]);
  await app.browser.pause(1_500);
  const once = await look(context, machine);
  context.record.verify(SET45.once, { isMet: once.asking.count === 1 && once.asking.title === ASKED && once.seen.retention === "6 items", observed: once.text, evidence: await context.evidence.step("step3-once", app) });
  context.record.verify(SET45.safe, { isMet: once.asking.focus.startsWith('button "Keep current setting"'), observed: told(once.asking), evidence: [] });
  await clickConfirmButton(app.browser, "Keep current setting");
  await waitForGone(app.browser, ".bw-confirm", 5_000).catch(() => false);
  await app.browser.pause(500);
  const kept = await look(context, machine);
  const isKept = kept.asking.count === 0 && kept.seen.number === "6" && kept.seen.retention === "6 items";
  context.record.verify(SET45.kept, { isMet: isKept, observed: `${kept.text}\nrecorded, not judged (no sentence in FEATURES): whether the focus went back to the number field: ${isFieldFocused(kept.asking)}`, evidence: await context.evidence.step("step4-kept", app) });
  await typeCount(machine, "1");
  await app.browser.$('.setting-keep button[aria-label^="Increase"]').click();
  await app.browser.pause(1_500);
  const typed = await look(context, machine);
  context.record.verify(SET45.typed, { isMet: typed.asking.count === 1 && typed.asking.title === ASKED && typed.seen.retention === "6 items", observed: `${typed.text}\nissue #380`, evidence: await context.evidence.step("step5-typed-plus", app) });
  context.record.verify(SET45.shown, { isMet: typed.seen.number === "1", observed: `the field behind the question shows "${typed.seen.number}"`, evidence: [] });
}

/** Step 6: the engine is held with SIGSTOP in the guest so the confirmed change stays under way long enough to look at. */
async function stepHeld(context: ScenarioContext, machine: Machine): Promise<boolean> {
  const { app } = machine;
  const pid = (await context.guest.exec("pgrep -x bitwired | head -1 || true")).trim();
  if (!/^\d+$/.test(pid)) throw new Error(`no engine process to hold in the guest (pgrep printed "${pid}")`);
  await context.guest.exec(`kill -STOP ${pid}`);
  let held = "";
  try {
    await clickConfirmButton(app.browser, "Remove from history");
    await app.browser.pause(1_000);
    const waiting = await app.browser.execute(readAsking);
    await press(machine.hypervisor, ["esc"]);
    await app.browser.pause(1_000);
    const afterEsc = await app.browser.execute(readAsking);
    held = `while the engine was held, 1 s after Remove from history:\n${told(waiting)}\n1 s after Esc:\n${told(afterEsc)}`;
    const isWaiting = waiting.focus.startsWith('button "Removing') && waiting.buttons.some((button) => button.label.startsWith("Removing") && button.isOff) && waiting.buttons.some((button) => button.label === "Keep current setting" && button.isOff) && afterEsc.count === 1;
    context.record.verify(SET45.waits, { isMet: isWaiting, observed: held, evidence: await context.evidence.step("step6-held", app) });
  } finally {
    // A failure to let the engine run again is noted and not thrown, so it cannot hide what failed before it.
    held += await context.guest.exec(`kill -CONT ${pid}`).then(() => "", (error: Error) => `\nkill -CONT failed: ${error.message}`);
  }
  await waitForGone(app.browser, ".bw-confirm", 5_000).catch(() => false);
  await retentionIs(context, "1 item", 5_000);
  const done = await look(context, machine);
  const isRemoved = done.asking.count === 0 && done.seen.retention === "1 item" && done.seen.jobs.length === 1;
  context.record.verify(SET45.removed, { isMet: isRemoved, observed: `after the engine ran again:\n${done.text}`, evidence: await context.evidence.step("step6-removed", app) });
  return isRemoved;
}

async function runSet45(context: ScenarioContext): Promise<boolean> {
  const machine = await prepare(context);
  await saveFive(context, machine);
  await stepsSaving(context, machine);
  await stepsAsking(context, machine);
  return stepHeld(context, machine);
}

export const HISTORY_QUESTION_SCENARIOS: Scenario[] = [
  { id: "QA-SET-45", title: "Keep history: when the number is saved, and the question while a change is under way", checks: Object.values(SET45), run: runSet45 },
];
