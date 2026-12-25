import { setTimeout as delay } from "node:timers/promises";
import { focusWindow, waitForMainWindow } from "../app/screens.ts";
import type { AppSession } from "../app/session.ts";
import { chooseLimit, CUSTOM_AMOUNT, openLimitPopover, readCustomField, readLimitChoices, readLimitControl, waitForLimitText } from "../app/statusLimit.ts";
import { press, typeInto } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import { waitFor } from "../run/wait.ts";
import { bytesOfSetting, LIM, PRESETS } from "./limitSpecs.ts";
import { recordOnScreen, stepAway, stepCli, stepTray, stepWindow } from "./steps/limitTray.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { engineOf, waitForState } from "./steps/jobs.ts";
import { describeRate, isWithin, measureRate } from "./steps/rate.ts";

const MB = 1_000_000;
/** The status bar's change is due within 1 s (F-2.4). */
const CHANGE_BOUND_MS = 1_000;
const WINDOW_MS = 30_000;

async function engineLimit(context: ScenarioContext): Promise<unknown> {
  return (await engineOf(context).settings())["limits.download"];
}

async function stepStart(context: ScenarioContext, app: AppSession): Promise<void> {
  await waitForMainWindow(app, 30_000);
  await focusWindow({ app, hypervisor: context.hypervisor }, 5_000);
  const control = await readLimitControl(app);
  const shots = await context.evidence.step("step1-start", app);
  context.record.verify(LIM.start, { isMet: control.text === "Speed limit: Unlimited" && !control.isDisabled, observed: JSON.stringify(control), evidence: shots });
}

async function stepChoices(context: ScenarioContext, app: AppSession): Promise<void> {
  await openLimitPopover(app);
  const choices = await readLimitChoices(app);
  await app.browser.execute(() => document.querySelector<HTMLElement>('.bw-popover [role="radio"]')?.focus());
  await press(context.hypervisor, ["down"]);
  // The guest takes a moment to deliver a real key (T0446's frame still lacked the popover); 2 s is the bound for it.
  const moved = await waitFor("focus on 1 MB/s", 2_000, async () => {
    const read = await readLimitChoices(app);
    return read.find((choice) => choice.isFocused)?.label === "1 MB/s" ? read : undefined;
  }).catch(() => readLimitChoices(app));
  const shots = await context.evidence.step("step1-popover", app);
  const labels = choices.map((choice) => choice.label);
  const isListed = JSON.stringify(labels) === JSON.stringify(PRESETS);
  const isUnlimitedChecked = choices.filter((choice) => choice.isChecked).map((choice) => choice.label).join() === "Unlimited";
  const focused = moved.find((choice) => choice.isFocused)?.label ?? "(none)";
  const observed = `choices: ${labels.join(" | ")}\nchecked: ${choices.filter((choice) => choice.isChecked).map((choice) => choice.label).join(", ") || "(none)"}\nfocus after Down from Unlimited: ${focused}`;
  context.record.verify(LIM.choices, { isMet: isListed && isUnlimitedChecked && focused === "1 MB/s", observed, evidence: shots });
}

async function stepPreset(context: ScenarioContext, app: AppSession): Promise<void> {
  await chooseLimit(app, "5 MB/s");
  const shown = await waitForLimitText(app, "Speed limit: 5 MB/s", CHANGE_BOUND_MS);
  const control = await readLimitControl(app);
  const setting = await engineLimit(context);
  const shots = await context.evidence.step("step1-preset", app);
  const isMet = shown.shown === "Speed limit: 5 MB/s" && !control.isOpen && bytesOfSetting(setting) === 5 * MB;
  const observed = `control: "${shown.shown}" after ${shown.afterMs} ms; popover open: ${control.isOpen}\nlimits.download: ${JSON.stringify(setting)}`;
  context.record.verify(LIM.preset, { isMet, observed, evidence: shots });
}

async function stepCustom(context: ScenarioContext, app: AppSession): Promise<void> {
  await openLimitPopover(app);
  await typeInto({ app, hypervisor: context.hypervisor }, `.bw-popover ${CUSTOM_AMOUNT}`, "1.5");
  const field = await readCustomField(app);
  await press(context.hypervisor, ["ret"]);
  const shown = await waitForLimitText(app, "Speed limit: 1.5 MB/s", CHANGE_BOUND_MS);
  const isClosed = !(await readLimitControl(app)).isOpen;
  await openLimitPopover(app);
  const checked = (await readLimitChoices(app)).filter((choice) => choice.isChecked).map((choice) => choice.label);
  const shots = await context.evidence.step("step1-custom", app);
  const isMet = field.unit === "MB/s" && shown.shown === "Speed limit: 1.5 MB/s" && isClosed && checked.length === 0;
  const observed = `typed "${field.amount}" with unit "${field.unit}", then Enter\ncontrol: "${shown.shown}" after ${shown.afterMs} ms; popover closed: ${isClosed}\nreopened, checked: ${checked.join(", ") || "(none)"}`;
  context.record.verify(LIM.custom, { isMet, observed, evidence: shots });
}

async function stepRefused(context: ScenarioContext, app: AppSession): Promise<void> {
  await typeInto({ app, hypervisor: context.hypervisor }, `.bw-popover ${CUSTOM_AMOUNT}`, "200000");
  await press(context.hypervisor, ["ret"]);
  const expected = "Enter a speed from 1 KB/s to 100 GB/s.";
  const field = await waitFor("the reason under the field", 2_000, async () => {
    const read = await readCustomField(app);
    return read.message ? read : undefined;
  }).catch(() => readCustomField(app));
  const control = await readLimitControl(app);
  const setting = await engineLimit(context);
  const shots = await context.evidence.step("step1-refused", app);
  await press(context.hypervisor, ["esc"]);
  const isMet = control.isOpen && field.message === expected && field.isInvalid && bytesOfSetting(setting) === 1.5 * MB;
  const observed = `typed "${field.amount}" with unit "${field.unit}", then Enter\npopover open: ${control.isOpen}; under the field: "${field.message}"; aria-invalid: ${field.isInvalid}\ncontrol: "${control.text}"; limits.download: ${JSON.stringify(setting)}`;
  context.record.verify(LIM.refused, { isMet, observed, evidence: shots });
}

/** Sets the cap from the popover: a preset by its label, or a number typed in the Custom field and Enter. */
async function setCap(context: ScenarioContext, app: AppSession, cap: { preset?: string; typed?: string }): Promise<void> {
  await openLimitPopover(app);
  if (cap.preset) return chooseLimit(app, cap.preset);
  await typeInto({ app, hypervisor: context.hypervisor }, `.bw-popover ${CUSTOM_AMOUNT}`, cap.typed ?? "");
  await press(context.hypervisor, ["ret"]);
}

/** Starts FX-LARGE unlimited and measures what the guest's link carries; 2.1 needs more than 10.3 MB/s. */
async function stepAccept(context: ScenarioContext, app: AppSession): Promise<string> {
  await setCap(context, app, { preset: "Unlimited" });
  await addThroughDialog(context, [fixtureUrl("FX-LARGE")], "step2-add");
  const job = await waitForState(context, "large.bin", "active", 10_000);
  await delay(3_000);
  const open = await measureRate(context, job.id, 5_000);
  const ceiling = `unlimited, the guest's link carried ${describeRate(open)}`;
  if (open.rate < 10.3 * MB) {
    context.record.blockRemaining([LIM.accept], `environment: ${ceiling}, less than the 10.3 MB/s a 10 MB/s cap needs to be seen`);
    return job.id;
  }
  await setCap(context, app, { preset: "10 MB/s" });
  await delay(2_000);
  const ten = await measureRate(context, job.id, WINDOW_MS);
  context.record.verify(LIM.accept, { isMet: isWithin(ten, 10 * MB, 0.03), observed: `${ceiling}
10 MB/s cap: ${describeRate(ten)}`, evidence: [] });
  return job.id;
}

async function stepHeld(context: ScenarioContext, app: AppSession, jobId: string): Promise<void> {
  await setCap(context, app, { typed: "2" });
  const shown = await waitForLimitText(app, "Speed limit: 2 MB/s", CHANGE_BOUND_MS);
  await delay(2_000);
  const two = await measureRate(context, jobId, WINDOW_MS);
  const shots = await context.evidence.step("step2-held", app);
  const observed = `control: "${shown.shown}" after ${shown.afterMs} ms
2 MB/s cap, from 2 s after: ${describeRate(two)}`;
  context.record.verify(LIM.held, { isMet: shown.shown === "Speed limit: 2 MB/s" && isWithin(two, 2 * MB, 0.03), observed, evidence: shots });
}

async function stepChanged(context: ScenarioContext, app: AppSession, jobId: string): Promise<void> {
  await openLimitPopover(app);
  const clickedAt = Date.now();
  await chooseLimit(app, "1 MB/s");
  const shown = await waitForLimitText(app, "Speed limit: 1 MB/s", CHANGE_BOUND_MS);
  await delay(Math.max(0, clickedAt + 1_000 - Date.now()));
  const one = await measureRate(context, jobId, 10_000);
  const shots = await context.evidence.step("step2-changed", app);
  const observed = `control: "${shown.shown}" after ${shown.afterMs} ms
1 MB/s cap, from 1 s after the click: ${describeRate(one)}`;
  context.record.verify(LIM.changed, { isMet: shown.shown === "Speed limit: 1 MB/s" && isWithin(one, 1 * MB, 0.03), observed, evidence: shots });
}

async function runLim01(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await stepStart(context, app);
  await stepChoices(context, app);
  await stepPreset(context, app);
  await stepCustom(context, app);
  await stepRefused(context, app);
  const jobId = await stepAccept(context, app);
  await stepHeld(context, app, jobId);
  await stepChanged(context, app, jobId);
  await stepTray(context, app);
  await stepWindow(context, app);
  await stepCli(context, app);
  recordOnScreen(context);
  context.record.notBuilt(LIM.schedule, { observed: "the scheduler is not built (FEATURES §5 Settings, Limits)", evidence: [] });
  await stepAway(context, app);
  // criteria §3: a BLOCKED check (2.1 on a guest link under 10.3 MB/s) and a NOT BUILT one (3.5, the schedule) are not
  // evaluated, so neither keeps the goal from being reached; a BLOCKED check still counts against the score.
  return context.record.checks.every((check) => ["PASS", "BLOCKED", "NOT BUILT"].includes(check.verdict));
}

export const LIMIT_SCENARIOS: Scenario[] = [{ id: "QA-LIM-01", title: "Set the speed limit from the status bar and the tray, and see it hold", checks: Object.values(LIM), run: runLim01 }];
