import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { installLauncherEntries, launchNote, LAUNCH_STDERR, openFilesWindow, startFromLauncher, type LauncherEntry } from "./steps/launcher.ts";
import { raiseField } from "./steps/raiseLog.ts";

const TOKEN = 'ARCHITECTURE §10.1 (#251): "From outside, on Linux, it calls GTK\'s `present` on the window, after `set_startup_id` with the activation token of the input that asked when there is one; GTK turns that into an `xdg-activation` request on Wayland"';
const ONCE = 'ARCHITECTURE §10.1 (#251): "A second start reads `XDG_ACTIVATION_TOKEN`, else `DESKTOP_STARTUP_ID`, once."';
const WINDOW = 'FEATURES §F-5.1 Settings, Window (#251): "brings it to the front with focus, by the system\'s activation request where focus is guarded (Wayland\'s `xdg-activation`) … The same holds for the main window"';

const STDERR = LAUNCH_STDERR;
/** Started by GNOME's launcher with the Wayland protocol trace on; StartupNotify=true, so the launcher has every reason to hand a token over. */
const ENTRY: LauncherEntry = { file: "bitwire-qt", name: "Bitwire QT", hasStartupNotify: true, isTraced: true };
const TOKEN_NAMES = /^(XDG_ACTIVATION_TOKEN|DESKTOP_STARTUP_ID)=/;

const spec = (id: string, docRefs: string[], expected: string): CheckSpec => ({ id, docRefs, expected, severityIfFail: "S3" });
const APP11 = {
  engine: spec("1.1", [ONCE], "after a first start from GNOME's launcher, the engine process's environment holds neither XDG_ACTIVATION_TOKEN nor DESKTOP_STARTUP_ID"),
  activate: spec("2.1", [TOKEN, WINDOW], "started again from the launcher with Files in front, the running app writes a window.raise line with trigger=second_instance token=true and sends an xdg_activation_v1 activate request, and the frame shows the Bitwire window in front"),
};

const count = async (context: ScenarioContext, pattern: string) => Number((await context.guest.exec(`grep -c -- '${pattern}' ${STDERR} 2>/dev/null || true`)).trim() || 0);

async function stepFirstStart(context: ScenarioContext): Promise<void> {
  await installLauncherEntries(context, [ENTRY]);
  await startFromLauncher(context, ENTRY, "step1");
  const pid = await waitFor("the engine runs", 60_000, async () => (await context.guest.exec("pgrep -x bitwired | head -1 || true")).trim() || undefined);
  const environment = (await context.guest.exec(`tr '\\0' '\\n' < /proc/${pid}/environ`)).split("\n");
  const tokens = environment.filter((line) => TOKEN_NAMES.test(line)).map((line) => line.replace(/=.*/, "=<set>"));
  const shell = (await context.guest.exec("tr '\\0' '\\n' < /proc/$(pgrep -x bitwire-desktop | head -1)/environ")).split("\n").filter((line) => TOKEN_NAMES.test(line)).map((line) => line.replace(/=.*/, "=<set>"));
  const observed = `launcher gave the started process: ${await launchNote(context, ENTRY)}\nengine pid ${pid}: ${tokens.join(", ") || "neither variable"}\ndesktop shell's own environment: ${shell.join(", ") || "neither variable"}`;
  context.record.verify(APP11.engine, { isMet: tokens.length === 0, observed, evidence: await context.evidence.step("step1-first-start") });
}

async function stepSecondStart(context: ScenarioContext): Promise<boolean> {
  await openFilesWindow(context);
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  await context.evidence.step("step2-files-in-front");
  const before = { raise: await count(context, "debug window.raise"), activate: await count(context, "xdg_activation_v1.*activate(") };
  await startFromLauncher(context, ENTRY, "step2");
  await waitFor("a window.raise line", 10_000, async () => ((await count(context, "debug window.raise")) > before.raise ? true : undefined)).catch(() => false);
  const line = (await context.guest.exec(`grep -- 'debug window.raise' ${STDERR} | tail -1 || true`)).trim();
  const requests = (await context.guest.exec(`grep -n -- 'xdg_activation' ${STDERR} | tail -12 | sed -E 's/"[^"]{12,}"/"<token>"/g' || true`)).trim();
  const activates = (await count(context, "xdg_activation_v1.*activate(")) - before.activate;
  const isMet = raiseField(line, "trigger") === "second_instance" && raiseField(line, "token") === "true" && activates > 0;
  const observed = `launcher gave the second start: ${await launchNote(context, ENTRY)}\nraise line: ${line || "(none written)"}\nnew xdg_activation_v1 activate requests from the app: ${activates}\nlast xdg_activation lines of the protocol trace (token values cut):\n${requests || "(none)"}`;
  context.record.verify(APP11.activate, { isMet, observed, evidence: await context.evidence.step("step2-second-start") });
  return isMet;
}

async function runApp11(context: ScenarioContext): Promise<boolean> {
  await stepFirstStart(context);
  const isMet = await stepSecondStart(context);
  await context.guest.exec(`cp ${STDERR} /tmp/qa-app.stderr`);
  return isMet;
}

export const LAUNCHER_START_SCENARIOS: Scenario[] = [
  { id: "QA-APP-11", title: "Started from the launcher, a second start hands its activation token on", checks: Object.values(APP11), run: runApp11 },
];
