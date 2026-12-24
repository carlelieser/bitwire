import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { installLauncherEntries, launchNote, LAUNCH_STDERR, openFilesWindow, SESSION, startFromLauncher, type LauncherEntry } from "./steps/launcher.ts";
import { raiseField } from "./steps/raiseLog.ts";

const TOKEN = 'ARCHITECTURE §10.1 (#251): a second start hands the activation token it was given to the running app, which uses it to bring the window forward (`token=true` in the window.raise line)';
/** StartupNotify=true and no protocol trace: the launcher's token with nothing else changed. */
const ENTRY: LauncherEntry = { file: "bitwire-qu", name: "Bitwire QU", hasStartupNotify: true };
const expected = (first: string) => `the first instance started ${first}, Files put in front, then Bitwire started again from GNOME's launcher (StartupNotify=true, no trace): the running app writes a window.raise line with trigger=second_instance token=true`;
const APP17: CheckSpec = { id: "1.1", docRefs: [TOKEN], expected: expected("from the launcher, by the same entry"), severityIfFail: "S3" };
const APP18: CheckSpec = { id: "1.1", docRefs: [TOKEN], expected: expected("from a shell with no token variable"), severityIfFail: "S3" };

const lines = async (context: ScenarioContext) => (await context.guest.exec(`grep -- 'debug window.raise' ${LAUNCH_STDERR} 2>/dev/null || true`)).split("\n").filter(Boolean);
const engineUp = (context: ScenarioContext) => waitFor("the engine runs", 60_000, async () => (await context.guest.exec("pgrep -x bitwired | head -1 || true")).trim() || undefined);

async function secondStart(context: ScenarioContext, check: CheckSpec, first: string): Promise<boolean> {
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  await openFilesWindow(context);
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  const before = (await lines(context)).length;
  await startFromLauncher(context, ENTRY, "second");
  await waitFor("a window.raise line", 10_000, async () => ((await lines(context)).length > before ? true : undefined)).catch(() => false);
  const line = (await lines(context)).at(-1) ?? "";
  await new Promise((resolve) => setTimeout(resolve, 1_500));
  const observed = `first instance: ${first}\nlauncher gave the second start: ${await launchNote(context, ENTRY)}\nraise line: ${line || "(none written)"}\nwhether the window came forward is read from the picture`;
  const isMet = raiseField(line, "trigger") === "second_instance" && raiseField(line, "token") === "true";
  context.record.verify(check, { isMet, observed, evidence: await context.evidence.step("second-start") });
  return isMet;
}

async function runApp17(context: ScenarioContext): Promise<boolean> {
  await installLauncherEntries(context, [ENTRY]);
  await startFromLauncher(context, ENTRY, "first");
  await engineUp(context);
  return secondStart(context, APP17, `from the launcher, untraced; ${await launchNote(context, ENTRY)}`);
}

async function runApp18(context: ScenarioContext): Promise<boolean> {
  await installLauncherEntries(context, [ENTRY]);
  await context.guest.exec(`${SESSION} nohup /home/qa/app/bitwire-desktop >/dev/null 2>> ${LAUNCH_STDERR} &`);
  await engineUp(context);
  return secondStart(context, APP18, "from a shell over SSH with neither token variable set");
}

export const LAUNCHER_FIRST_SCENARIOS: Scenario[] = [
  { id: "QA-APP-17", title: "Launcher-started app, second launcher start: the token arrives (no trace)", checks: [APP17], run: runApp17 },
  { id: "QA-APP-18", title: "Shell-started app, second launcher start: the token arrives", checks: [APP18], run: runApp18 },
];
