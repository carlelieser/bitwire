import { waitForMainWindow } from "../app/screens.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { openFilesWindow, SESSION } from "./steps/launcher.ts";
import { raiseField, raiseLines } from "./steps/raiseLog.ts";

const RULE = "A-114 (ARCHITECTURE §10.1, #251): an activation token is opaque, 1 to 1,024 bytes of UTF-8 with no control characters, so a space and \"é\" are accepted; a variable set but empty means none given. \"Only the process that refused a token says `rejected`. A start whose own variable holds a refused token writes `bitwire: debug window.start token=rejected` to stderr before it hands over … It hands nothing over, so the running instance's line for it says `token=false`\"; the running instance's line says `rejected` \"when the arguments carried one that this process refused\"";
const START_LINE = "bitwire: debug window.start token=rejected";
/** The second start's own stderr, written anew for each case. */
const SECOND_STDERR = "/tmp/qa-second-start.stderr";

/** `given` is a shell word list put before or after the binary: a variable assignment or a typed argument. */
interface Case { check: CheckSpec; label: string; variable?: string; argument?: string; want: string; hasStartLine: boolean }

function spec(id: string, how: string, want: string, hasStartLine: boolean): CheckSpec {
  const start = hasStartLine ? `the second start writes \`${START_LINE}\` to its own stderr` : "the second start writes no window.start line";
  return { id, docRefs: [RULE], expected: `with Files in front, Bitwire is started again from a shell with ${how}: the running app writes a window.raise line with token=${want}, and ${start}`, severityIfFail: "S3" };
}

/** Made-up values, written as printf formats so no odd byte passes through the harness's own shell quoting. */
const CASES: Case[] = [
  { check: spec("1.1", "XDG_ACTIVATION_TOKEN set to a made-up value holding a tab (0x09)", "false", true), label: "a tab, in the variable", variable: "qa\\tmade-up", want: "false", hasStartLine: true },
  { check: spec("1.2", "XDG_ACTIVATION_TOKEN set to a made-up value holding a space and \"é\"", "true", false), label: "a space and é, in the variable", variable: "qa made-up \\303\\251", want: "true", hasStartLine: false },
  { check: spec("1.3", "XDG_ACTIVATION_TOKEN set and empty", "false", false), label: "empty, in the variable", variable: "", want: "false", hasStartLine: false },
  { check: spec("1.4", "neither variable and a typed `--activation-token=` argument holding a tab", "rejected", false), label: "a tab, in a typed argument", argument: "qa\\tmade-up", want: "rejected", hasStartLine: false },
];

function command(item: Case): string {
  const variable = item.variable === undefined ? "" : `XDG_ACTIVATION_TOKEN="$(printf '${item.variable}')"`;
  const argument = item.argument === undefined ? "" : `"--activation-token=$(printf '${item.argument}')"`;
  return `${SESSION} ${variable} timeout 20 /home/qa/app/bitwire-desktop ${argument} >/dev/null 2>${SECOND_STDERR} || true`;
}

async function runCase(context: ScenarioContext, item: Case): Promise<boolean> {
  const before = (await raiseLines(context)).length;
  await context.guest.exec(command(item));
  const line = await waitFor("a new window.raise line", 10_000, async () => (await raiseLines(context)).slice(before).join(" / ") || undefined).catch(() => "(no line within 10 s)");
  const stderr = (await context.guest.exec(`cat ${SECOND_STDERR} 2>/dev/null || true`)).trim();
  const hasStartLine = stderr.split("\n").includes(START_LINE);
  const isMet = raiseField(line, "token") === item.want && hasStartLine === item.hasStartLine;
  const observed = `token given: ${item.label} (made up by the harness, not issued by GNOME)\nrunning app: ${line}\nthe second start's own stderr:\n${stderr || "(empty)"}`;
  context.record.verify(item.check, { isMet, observed, evidence: await context.evidence.step(item.check.id) });
  return isMet;
}

/** Starts Bitwire again with each made-up token and reads what both processes write. */
async function runApp20(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  await openFilesWindow(context);
  await waitFor("the main window loses the keyboard focus", 20_000, async () => ((await app.browser.execute(() => document.hasFocus())) ? undefined : true));
  let isAllMet = true;
  for (const item of CASES) {
    isAllMet = (await runCase(context, item)) && isAllMet;
    await new Promise((resolve) => setTimeout(resolve, 5_000));
  }
  return isAllMet;
}

export const TOKEN_SHAPE_SCENARIOS: Scenario[] = [
  { id: "QA-APP-20", title: "A token's shape: a control character is refused by the process that reads it, a space and é are not", checks: CASES.map((item) => item.check), run: runApp20 },
];
