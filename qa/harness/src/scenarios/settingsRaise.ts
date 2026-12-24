import { waitForMainWindow, type Machine } from "../app/screens.ts";
import { openSettings, settingsHandles } from "../app/settings.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { waitForState } from "./steps/jobs.ts";
import { windowState } from "./steps/windowState.ts";

const RAISE = 'P-52 (QA-QB4), to be FEATURES §F-5.1 Settings, Window: "opening it while it is open brings it to the front with focus, by the system\'s activation request where focus is guarded (Wayland\'s `xdg-activation`), and asks for attention if even that is refused."';

const SET43: Record<"afterAdd" | "afterClick" | "afterTitleBar", CheckSpec> = {
  afterAdd: { id: "1.1", docRefs: [RAISE], expected: "after a download was added and finished in the main window with Settings open behind it, Ctrl+, gives Settings the keyboard focus within 5 s", severityIfFail: "S3" },
  afterClick: { id: "2.1", docRefs: [RAISE], expected: "after a click inside the main window's list, Ctrl+, gives Settings the keyboard focus within 5 s", severityIfFail: "S3" },
  afterTitleBar: { id: "3.1", docRefs: [RAISE], expected: "with the main window already in front, a click on its title bar and Ctrl+, at once after it gives Settings the keyboard focus within 5 s", severityIfFail: "S3" },
};

const LIST_AREA = { x: 680, y: 600 };
const TITLE_BAR = { x: 720, y: 49 };

/** Presses Ctrl+, on the real keyboard and reports whether the Settings window then holds the keyboard focus. */
async function pressAndSee(machine: Machine, windows: { main: string; settings: string }): Promise<boolean> {
  await press(machine.hypervisor, ["ctrl", "comma"]);
  await machine.app.browser.switchToWindow(windows.settings);
  const isRaised = await waitFor("Settings has keyboard focus", 5_000, async () => ((await machine.app.browser.execute(() => document.hasFocus())) ? true : undefined)).catch(() => false);
  await machine.app.browser.switchToWindow(windows.main);
  return isRaised;
}

async function runSet43(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const machine = { app, hypervisor: context.hypervisor };
  await waitForMainWindow(app, 30_000);
  const main = await openSettings(machine, 10_000);
  const windows = { main, settings: (await settingsHandles(app))[0] ?? "" };
  await app.browser.switchToWindow(main);
  await addThroughDialog(context, [fixtureUrl("FX-SMALL")], "setup-add");
  await waitForState(context, "small.bin", "complete", 60_000);
  const before = await windowState(context, app);
  const beforeShots = await context.evidence.step("step1-after-add", app);
  const isRaised = await pressAndSee(machine, windows);
  const shots = await context.evidence.step("step1-after-shortcut", app);
  context.record.verify(SET43.afterAdd, { isMet: isRaised, observed: `Settings has the keyboard focus within 5 s: ${isRaised ? "yes" : "no"}\nbefore the key:\n${before}\nafter the key:\n${await windowState(context, app)}`, evidence: [...beforeShots, ...shots] });
  await machine.hypervisor.click(TITLE_BAR);
  await machine.hypervisor.click(LIST_AREA);
  const hasMainFocus = await waitFor("main window has keyboard focus", 5_000, async () => ((await app.browser.execute(() => document.hasFocus())) ? true : undefined)).catch(() => false);
  const clicked = await windowState(context, app);
  const isRaisedAfterClick = await pressAndSee(machine, windows);
  const clickShots = await context.evidence.step("step2-after-click-and-shortcut", app);
  context.record.verify(SET43.afterClick, { isMet: isRaisedAfterClick, observed: `Settings has the keyboard focus within 5 s: ${isRaisedAfterClick ? "yes" : "no"}\nmain window took the focus within 5 s of the clicks: ${hasMainFocus ? "yes" : "no"}\nafter the click, before the key:\n${clicked}\nafter the key:\n${await windowState(context, app)}`, evidence: clickShots });
  await stepTitleBar(context, machine, windows);
  return isRaised;
}

/** The sequence of runs T1245, T1249 and T1313: the main window is in front already, its title bar is clicked, and the key follows at once. */
async function stepTitleBar(context: ScenarioContext, machine: Machine, windows: { main: string; settings: string }): Promise<void> {
  await machine.hypervisor.click(TITLE_BAR);
  await machine.hypervisor.click(LIST_AREA);
  await waitFor("main window has keyboard focus", 5_000, async () => ((await machine.app.browser.execute(() => document.hasFocus())) ? true : undefined)).catch(() => false);
  await machine.hypervisor.click(TITLE_BAR);
  const isRaised = await pressAndSee(machine, windows);
  const shots = await context.evidence.step("step3-after-title-bar-and-shortcut", machine.app);
  context.record.verify(SET43.afterTitleBar, { isMet: isRaised, observed: `Settings has the keyboard focus within 5 s: ${isRaised ? "yes" : "no"}\nafter the key:\n${await windowState(context, machine.app)}`, evidence: shots });
}

export const SETTINGS_RAISE_SCENARIOS: Scenario[] = [
  { id: "QA-SET-43", title: "Settings comes forward after work in the main window", checks: Object.values(SET43), run: runSet43 },
];
