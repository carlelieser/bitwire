import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { installLauncherEntries, launchNote, LAUNCH_STDERR_DIR, LAUNCH_TIMES, openFilesWindow, SESSION, startFromLauncher, type LauncherEntry } from "./steps/launcher.ts";
import { raiseField } from "./steps/raiseLog.ts";

const TOKEN = 'ARCHITECTURE §10.1 (#251): a second start hands the activation token it was given to the running app, which uses it to bring the window forward (`token=true` in the window.raise line)';
/** StartupNotify=true and no protocol trace: the launcher's token with nothing else changed. */
const ENTRY: LauncherEntry = { file: "bitwire-qu", name: "Bitwire QU", hasStartupNotify: true };
/** The same with no space in its name, as the real entry "Bitwire" has none. */
const PLAIN: LauncherEntry = { file: "bitwire-qv", name: "BitwireQV", hasStartupNotify: true };
const expected = (first: string) => `the first instance started ${first}, Files put in front, then Bitwire started again from GNOME's launcher (StartupNotify=true, no trace): the running app writes a window.raise line with trigger=second_instance token=true`;
const APP17: CheckSpec = { id: "1.1", docRefs: [TOKEN], expected: expected("from the launcher, by the same entry"), severityIfFail: "S3" };
const APP18: CheckSpec = { id: "1.1", docRefs: [TOKEN], expected: expected("from a shell with no token variable"), severityIfFail: "S3" };

const lines = async (context: ScenarioContext) => (await context.guest.exec(`cat ${LAUNCH_STDERR_DIR}/*.stderr 2>/dev/null | grep -- 'debug window.raise' || true`)).split("\n").filter(Boolean);
const engineUp = (context: ScenarioContext) => waitFor("the engine runs", 60_000, async () => (await context.guest.exec("pgrep -x bitwired | head -1 || true")).trim() || undefined);

async function secondStart(context: ScenarioContext, check: CheckSpec, first: string, entry: LauncherEntry = ENTRY): Promise<boolean> {
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  await openFilesWindow(context);
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  const before = (await lines(context)).length;
  await startFromLauncher(context, entry, "second");
  await waitFor("a window.raise line", 10_000, async () => ((await lines(context)).length > before ? true : undefined)).catch(() => false);
  const line = (await lines(context)).at(-1) ?? "";
  await new Promise((resolve) => setTimeout(resolve, 1_500));
  const shots = await context.evidence.step("second-start");
  await new Promise((resolve) => setTimeout(resolve, 9_000));
  const files = await context.guest.exec(`cd ${LAUNCH_STDERR_DIR} && for file in *.stderr; do echo "--- stderr of pid \${file%.stderr} ($(wc -l < $file) lines), last 40:"; tail -n 40 $file; done 2>/dev/null || true`);
  const times = (await context.guest.exec(`cat ${LAUNCH_TIMES} 2>/dev/null || true`)).trim() || "(no process started by the entry has ended)";
  const running = (await context.guest.exec("pgrep -x -a bitwire-desktop || true")).trim().replaceAll("\n", "; ");
  const observed = `first instance: ${first}\nlauncher gave the second start: ${await launchNote(context, entry)}\nraise line: ${line || "(none written)"}\nprocesses the entry started that have ended, and how long each lived: ${times}\nbitwire-desktop processes 10 s after the second start: ${running}\neach process's whole stderr, 10 s after the second start:\n${files}\nwhether the window came forward is read from the picture`;
  const isMet = raiseField(line, "trigger") === "second_instance" && raiseField(line, "token") === "true";
  context.record.verify(check, { isMet, observed, evidence: shots });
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
  await context.guest.exec(`${SESSION} nohup /home/qa/app/bitwire-desktop >/dev/null 2>> ${LAUNCH_STDERR_DIR}/shell-start.stderr &`);
  await engineUp(context);
  return secondStart(context, APP18, "from a shell over SSH with neither token variable set");
}

const APP19: CheckSpec = { ...APP17, expected: `${expected("from the launcher, by the same entry")}; the entry's name ("${PLAIN.name}") has no space` };

async function runApp19(context: ScenarioContext): Promise<boolean> {
  await installLauncherEntries(context, [PLAIN]);
  await startFromLauncher(context, PLAIN, "first");
  await engineUp(context);
  return secondStart(context, APP19, `from the launcher, untraced; ${await launchNote(context, PLAIN)}`, PLAIN);
}

export const LAUNCHER_FIRST_SCENARIOS: Scenario[] = [
  { id: "QA-APP-17", title: "Launcher-started app, second launcher start: the token arrives (no trace)", checks: [APP17], run: runApp17 },
  { id: "QA-APP-18", title: "Shell-started app, second launcher start: the token arrives", checks: [APP18], run: runApp18 },
  { id: "QA-APP-19", title: "Launcher-started app whose entry name has no space, second launcher start: the token arrives", checks: [APP19], run: runApp19 },
];
