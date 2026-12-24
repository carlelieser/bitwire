import { waitForMainWindow } from "../app/screens.ts";
import { activateTrayItem } from "../app/tray.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { fixtureUrl } from "./steps/files.ts";
import { installLauncherEntries, launchNote, openFilesWindow, SESSION, startFromLauncher, type LauncherEntry } from "./steps/launcher.ts";
import { raiseField, raiseLines } from "./steps/raiseLog.ts";
import { windowState } from "./steps/windowState.ts";

const WINDOW = 'FEATURES §F-5.1 Settings, Window (#251): "opening it while it is open brings it to the front with focus, by the system\'s activation request where focus is guarded (Wayland\'s `xdg-activation`), and asks for attention if even that is refused. The same holds for the main window and the standalone add window."';
const TOKEN = 'ARCHITECTURE §10.1 (#251): "A second start reads `XDG_ACTIVATION_TOKEN`, else `DESKTOP_STARTUP_ID`, once."';
const NO_TOKEN = 'ARCHITECTURE §10.1 (#251): "A request from outside the app with no token (the tray, …; a notification; a start without one) also sets the window\'s urgency hint, which the window\'s gaining focus clears."';
const LINE = 'ARCHITECTURE §10.1 (#251): "Each attempt writes one line to the shell\'s stderr, `bitwire: debug window.raise` followed by `window` (its label), `trigger` …, `token` (whether one came, never its value), `active` …, `urgency_hint` and `transient_for` …, and `outcome`"';
const RULING = "P-67: each brings the window to the front, or asks for attention where the desktop gives no token, and both pass";

const PLAIN: LauncherEntry = { file: "bitwire-qa", name: "Bitwire QA", hasStartupNotify: false };
const NOTIFYING: LauncherEntry = { file: "bitwire-qn", name: "Bitwire QN", hasStartupNotify: true };
const FRONT_BOUND_MS = 5_000;

const spec = (id: string, docRefs: string[], expected: string): CheckSpec => ({ id, docRefs, expected, severityIfFail: "S3" });
const covered = "with a Files window in front and the main window not active";
const eitherWay = "the main window takes the keyboard focus within 5 s, or, the line showing no token, the raise succeeds and GNOME's attention notice shows in the picture";

const APP10 = {
  terminal: spec("1.1", [WINDOW, NO_TOKEN, LINE, RULING], `${covered}, bitwire-desktop started again from a shell: ${eitherWay}; the line reads trigger=second_instance token=false active=main:false`),
  open: spec("2.1", [WINDOW, NO_TOKEN, LINE, RULING], `${covered}, the same start with --open and a link: ${eitherWay}; active=main:false`),
  launcher: spec("3.1", [WINDOW, TOKEN, LINE, RULING], `${covered}, started again from GNOME's launcher through an entry without StartupNotify: if the launcher set a token variable the main window takes the keyboard focus within 5 s and the line reads token=true; if it set none, ${eitherWay}`),
  notifying: spec("3.2", [WINDOW, TOKEN, LINE, RULING], `${covered}, the same through an entry with StartupNotify=true: if the launcher set a token variable the main window takes the keyboard focus within 5 s and the line reads token=true; if it set none, ${eitherWay}`),
  tray: spec("4.1", [WINDOW, NO_TOKEN, LINE, RULING], `${covered}, the tray menu's Open Bitwire: ${eitherWay}; the line reads trigger=tray token=false active=main:false`),
};

type Seen = { hasFocus: boolean; line: string; state: string; note?: string };

const mainHasFocus = async (context: ScenarioContext) => (await context.launchedApp()).browser.execute(() => document.hasFocus());

/** Puts a new Files window in front and waits until the main window has stayed without the focus for 2 s. */
async function coverMain(context: ScenarioContext): Promise<void> {
  await press(context.hypervisor, ["esc"]);
  await openFilesWindow(context);
  await waitFor("the main window stays without the keyboard focus", 20_000, async () => {
    if (await mainHasFocus(context)) return undefined;
    await new Promise((resolve) => setTimeout(resolve, 2_000));
    return (await mainHasFocus(context)) ? undefined : true;
  });
}

/** Covers the main window, runs the trigger, and reports whether the window took the focus and the line the raise wrote. */
async function trigger(context: ScenarioContext, act: () => Promise<unknown>): Promise<Seen> {
  const app = await context.launchedApp();
  await coverMain(context);
  const before = (await raiseLines(context)).length;
  await act();
  const hasFocus = await waitFor("the main window has the keyboard focus", FRONT_BOUND_MS, async () => ((await mainHasFocus(context)) ? true : undefined)).catch(() => false);
  const line = (await raiseLines(context)).slice(before).at(-1) ?? "";
  return { hasFocus, line, state: await windowState(context, app) };
}

const describe = (seen: Seen) => `${seen.note ? `launcher gave the started process: ${seen.note}\n` : ""}main window took the keyboard focus within 5 s: ${seen.hasFocus}\nraise line: ${seen.line || "(none written)"}\n${seen.state}`;
const has = (seen: Seen, fields: Record<string, string>) => Object.entries(fields).every(([name, value]) => raiseField(seen.line, name) === value);
const wasCovered = (seen: Seen) => /active=\S*main:false/.test(seen.line);
/** P-67's two passes for a start with no token: in front, or the raise made and attention asked (the picture shows the notice). */
const isEitherWay = (seen: Seen) => wasCovered(seen) && has(seen, { token: "false", outcome: "ok" });

const secondStart = (context: ScenarioContext, args: string) => context.guest.exec(`${SESSION} timeout 20 /home/qa/app/bitwire-desktop ${args} >/tmp/qa-second-start.txt 2>&1; true`);

async function checkLauncher(context: ScenarioContext, entry: LauncherEntry, check: CheckSpec, label: string): Promise<boolean> {
  const seen = await trigger(context, () => startFromLauncher(context, entry, label));
  seen.note = await launchNote(context, entry);
  const hasToken = / set/.test(seen.note);
  const isMet = hasToken ? seen.hasFocus && has(seen, { trigger: "second_instance", token: "true" }) : isEitherWay(seen) && has(seen, { trigger: "second_instance" });
  context.record.verify(check, { isMet, observed: describe(seen), evidence: await context.evidence.step(label, await context.launchedApp()) });
  return isMet;
}

async function runApp10(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  await installLauncherEntries(context, [PLAIN, NOTIFYING]);
  const terminal = await trigger(context, () => secondStart(context, ""));
  context.record.verify(APP10.terminal, { isMet: isEitherWay(terminal) && has(terminal, { trigger: "second_instance" }), observed: describe(terminal), evidence: await context.evidence.step("step1-terminal", app) });
  const open = await trigger(context, () => secondStart(context, `--open ${fixtureUrl("FX-SMALL")}`));
  context.record.verify(APP10.open, { isMet: isEitherWay(open) && has(open, { trigger: "second_instance" }), observed: describe(open), evidence: await context.evidence.step("step2-open", app) });
  const isPlainRight = await checkLauncher(context, PLAIN, APP10.launcher, "step3-launcher");
  const isNotifyingRight = await checkLauncher(context, NOTIFYING, APP10.notifying, "step3-launcher-notify");
  const tray = await trigger(context, () => activateTrayItem(context.guest, "Open Bitwire"));
  context.record.verify(APP10.tray, { isMet: isEitherWay(tray) && has(tray, { trigger: "tray" }), observed: describe(tray), evidence: await context.evidence.step("step4-tray", app) });
  return isPlainRight && isNotifyingRight;
}

export const WINDOW_RAISE_SCENARIOS: Scenario[] = [
  { id: "QA-APP-10", title: "Opening Bitwire again brings its window forward", checks: Object.values(APP10), run: runApp10 },
];
