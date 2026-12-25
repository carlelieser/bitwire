import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { installLauncherEntries, launchNote, LAUNCH_STDERR_DIR, openFilesWindow, startFromLauncher, type LauncherEntry } from "./steps/launcher.ts";

const TAKE = 'ARCHITECTURE §10.1 (#251): "On Linux the first statement of `run` … reads `XDG_ACTIVATION_TOKEN`, else `DESKTOP_STARTUP_ID`, and removes each that is set … GTK 3.24 … copies `DESKTOP_STARTUP_ID` in the library constructor … so the copy goes with the window\'s first map"; "Linux debug builds assert `/proc/self/task` has one entry"';
const WINDOW = 'FEATURES §F-5.1 Settings, Window (#251): "brings it to the front with focus … The same holds for the main window"';
const ENTRY: LauncherEntry = { file: "bitwire-qw", name: "Bitwire QW", hasStartupNotify: true };

const spec = (id: string, expected: string): CheckSpec => ({ id, docRefs: [TAKE, WINDOW], expected, severityIfFail: "S2" });
const CHECKS = {
  start: spec("1.1", "with a Files window open and in front, Bitwire is started from GNOME's launcher for the first time: the process still runs 10 s later and its stderr holds no panic and no window.start line"),
  keys: spec("1.2", "the new window has the keyboard: Ctrl+, pressed once with nothing clicked opens Settings, so Bitwire has one more WebKit web process than before the press; the picture shows the Settings window"),
};

const stderrOf = async (context: ScenarioContext) => (await context.guest.exec(`cat ${LAUNCH_STDERR_DIR}/*.stderr 2>/dev/null || true`)).trim();

async function stepStart(context: ScenarioContext): Promise<boolean> {
  await installLauncherEntries(context, [ENTRY]);
  await openFilesWindow(context);
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  const files = await context.evidence.step("step1-files-in-front");
  await startFromLauncher(context, ENTRY, "step1");
  await waitFor("the engine runs", 60_000, async () => (await context.guest.exec("pgrep -x bitwired | head -1 || true")).trim() || undefined).catch(() => undefined);
  await new Promise((resolve) => setTimeout(resolve, 10_000));
  const shots = await context.evidence.step("step1-first-start");
  const running = (await context.guest.exec("pgrep -x -a bitwire-desktop || true")).trim().replaceAll("\n", "; ");
  const stderr = await stderrOf(context);
  const isMet = running !== "" && !/panicked|window\.start/.test(stderr);
  const observed = `launcher gave the first start: ${await launchNote(context, ENTRY)}\nbitwire-desktop processes 10 s after the engine ran: ${running || "(none)"}\nthe process's whole stderr:\n${stderr || "(empty)"}\nwhether the window is in front of Files is read from the picture`;
  context.record.verify(CHECKS.start, { isMet, observed, evidence: [...files, ...shots] });
  return isMet;
}

/** Bitwire's WebKit web processes: one for each window it shows. */
const webProcesses = async (context: ScenarioContext) => Number((await context.guest.exec("pgrep -c -f WebKitWebProcess || true")).trim() || 0);

async function stepKeys(context: ScenarioContext): Promise<boolean> {
  const before = await webProcesses(context);
  await press(context.hypervisor, ["ctrl", "comma"]);
  const after = await waitFor("one more web process", 10_000, async () => ((await webProcesses(context)) > before ? webProcesses(context) : undefined)).catch(() => before);
  await new Promise((resolve) => setTimeout(resolve, 3_000));
  const shots = await context.evidence.step("step2-after-the-press");
  const isMet = after > before;
  context.record.verify(CHECKS.keys, { isMet, observed: `WebKit web processes before Ctrl+,: ${before}; within 10 s after: ${after}\nwhether Settings shows is read from the picture`, evidence: shots });
  return isMet;
}

async function runApp21(context: ScenarioContext): Promise<boolean> {
  const isStarted = await stepStart(context);
  return (await stepKeys(context)) && isStarted;
}

export const LAUNCHER_FOCUS_SCENARIOS: Scenario[] = [
  { id: "QA-APP-21", title: "A first start from the launcher comes in front of an open window and takes the keyboard", checks: Object.values(CHECKS), run: runApp21 },
];
