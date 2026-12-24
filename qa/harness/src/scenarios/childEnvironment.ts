import { APP_ENV_FILE } from "../app/session.ts";
import { waitForMainWindow } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { rowFor, waitForState } from "./steps/jobs.ts";

const ONCE = 'ARCHITECTURE §10.1 (#251): the activation token the shell was started with is used once and is not handed on to the programs the shell starts (Lead B, 2026-12-24: "the token is gone from the engine child\'s environment and from a browser opened from the app")';
const NAMES = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
const FILE = "report été.pdf";

const spec = (id: string, expected: string): CheckSpec => ({ id, docRefs: [ONCE], expected, severityIfFail: "S3" });
const APP16 = {
  engine: spec("1.1", "with the shell started holding both token variables (made-up values, set by the harness), the engine process's environment holds neither"),
  opened: spec("2.1", `Open on the finished ${FILE} starts a program to show it, and that program's environment holds neither variable (or the program is not the shell's descendant at all, started through the desktop's portal)`),
};

type Process = { pid: string; parent: string; name: string };

async function processes(context: ScenarioContext): Promise<Process[]> {
  const text = await context.guest.exec("ps -eo pid=,ppid=,comm=");
  return text.split("\n").map((line) => line.trim().split(/\s+/)).filter((words) => words.length >= 3).map(([pid, parent, ...name]) => ({ pid: pid as string, parent: parent as string, name: name.join(" ") }));
}

/** Which of the token variables a process's first environment holds; values are never read out. */
async function tokensOf(context: ScenarioContext, pid: string): Promise<string> {
  const held = (await context.guest.exec(`tr '\\0' '\\n' < /proc/${pid}/environ 2>/dev/null | grep -oE '^(${NAMES.join("|")})=' || true`)).trim();
  return held ? held.replaceAll("\n", " ").replaceAll("=", "=<set>") : "neither variable";
}

/** The chain of parents from a process up to pid 1, by name. */
function chain(all: Process[], pid: string): string {
  const names: string[] = [];
  for (let at = all.find((one) => one.pid === pid); at && names.length < 8; at = all.find((one) => one.pid === at?.parent)) names.push(`${at.name}(${at.pid})`);
  return names.join(" < ");
}

async function checkEngine(context: ScenarioContext): Promise<boolean> {
  const all = await processes(context);
  const shell = all.find((one) => one.name === "bitwire-desktop");
  const engine = await waitFor("the engine runs", 60_000, async () => (await processes(context)).find((one) => one.name === "bitwired"));
  const held = await tokensOf(context, engine.pid);
  const observed = `the shell was started by tauri-driver with ${NAMES.join(" and ")} set to made-up values\nshell pid ${shell?.pid}: ${shell ? await tokensOf(context, shell.pid) : "not found"} (its first environment, as the kernel keeps it)\nengine pid ${engine.pid}, parent ${engine.parent}: ${held}`;
  context.record.verify(APP16.engine, { isMet: held === "neither variable", observed, evidence: await context.evidence.step("step1-started") });
  return held === "neither variable";
}

async function checkOpened(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await addThroughDialog(context, [fixtureUrl("FX-CD")], "step2-add");
  await waitForState(context, FILE, "complete", 60_000);
  const before = new Set((await processes(context)).map((one) => one.pid));
  await (await rowFor(app, FILE)).click();
  await press(context.hypervisor, ["ret"]);
  await new Promise((resolve) => setTimeout(resolve, 8_000));
  const all = await processes(context);
  const fresh = all.filter((one) => !before.has(one.pid) && !/^(ps|sshd|sh|bash|tr|grep)$/.test(one.name));
  const lines: string[] = [];
  for (const one of fresh) lines.push(`${one.name}(${one.pid}): ${await tokensOf(context, one.pid)} | parents: ${chain(all, one.pid)}`);
  const isMet = fresh.length > 0 && lines.every((line) => line.includes(": neither variable"));
  const observed = `Enter on the finished row (FEATURES: "Double-click or Enter | Completed: open the file")\nprograms started in the 8 s after:\n${lines.join("\n") || "(none)"}`;
  context.record.verify(APP16.opened, { isMet, observed, evidence: await context.evidence.step("step2-opened", app) });
  return isMet;
}

async function runApp16(context: ScenarioContext): Promise<boolean> {
  await context.guest.exec(`echo '${NAMES.map((name) => `${name}=qa-made-up-token`).join(" ")}' > ${APP_ENV_FILE}`);
  await waitForMainWindow(await context.launchedApp(), 30_000);
  const isEngineMet = await checkEngine(context);
  const isOpenedMet = await checkOpened(context);
  return isEngineMet && isOpenedMet;
}

export const CHILD_ENVIRONMENT_SCENARIOS: Scenario[] = [
  { id: "QA-APP-16", title: "Programs the shell starts do not inherit its activation token", checks: Object.values(APP16), run: runApp16 },
];
