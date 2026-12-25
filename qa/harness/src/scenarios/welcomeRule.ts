import { join } from "node:path";
import { quote } from "../guest/files.ts";
import { buildLabel } from "../run/report.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const NEW = 'FEATURES §F-5.1 Welcome flow: "It shows on the first launch with a new data folder"';
const USED = 'FEATURES §F-5.1 Welcome flow: "a data folder […] that holds a setting the person changed, […] when this version first opens it, counts as set up." (the sentence also names a download ever added, a queue created, an installed plugin and a connected extension: not run here)';
const UNUSED = 'FEATURES §F-5.1 Welcome flow: "It shows on the first launch with a new data folder", read with the sentence on what counts as set up: a folder opened and never used holds none of the things it lists';
const NOT_RUN = "not run in this scenario: a folder in which a download was added, a queue created, a plugin installed, or the extension connected (the earlier build's CLI has only config)";
const KEY = "ARCHITECTURE §12.4: \"`welcome.version` | `0` | The welcome flow last finished or skipped (F-5.1)\"";
const RESET = 'ARCHITECTURE §12.4: "It leaves `welcome.version` as it is too, so restoring every setting leaves the welcome flow finished; a reset that names it clears it."';

const WEL16 = {
  fresh: spec("1.1", [NEW, KEY], "in a new data folder, config get welcome.version prints 0", "S2"),
  unused: spec("2.1", [UNUSED, KEY], "the earlier build opens a data folder (config get connections.per_job exits 0 and prints 8) and nothing is done in it; this build reads welcome.version 0 there", "S2"),
  changed: spec("3.1", [USED], "the earlier build changes a setting in a data folder (config set exits 0); this build reads welcome.version 1 there", "S2"),
  kept: spec("4.1", [RESET], "config reset with no key exits 0, puts connections.per_job back to 8 and leaves welcome.version at 1", "S2"),
  cleared: spec("4.2", [RESET], "config reset welcome.version makes it 0", "S3"),
};

const ROOT = "/tmp/qa-welcome";
const OLDER = "/tmp/qa-older-build";

type Ran = { line: string; code: number; out: string; err: string };

/** Runs one `bitwire` of the build in `dir` against a data folder, off a TTY; never throws for a nonzero exit. */
async function cli(context: ScenarioContext, dir: string, folder: string, args: string[]): Promise<Ran> {
  const line = `bitwire --data-dir ${folder} ${args.join(" ")}`;
  const command = [`${dir}/bitwire`, "--data-dir", folder, ...args].map(quote).join(" ");
  const code = await context.guest.exec(`cd ~ && { ${command} > /tmp/qa-wel.out 2> /tmp/qa-wel.err < /dev/null; echo $?; }`);
  return { line, code: Number(code.trim()), out: (await context.guest.exec("cat /tmp/qa-wel.out")).trim(), err: (await context.guest.exec("cat /tmp/qa-wel.err")).trim() };
}

const told = (build: string, ran: Ran) => `[${build}] $ ${ran.line}\nexit ${ran.code}; stdout: ${ran.out || "(empty)"}; stderr: ${ran.err || "(empty)"}`;

/** Ends every engine in the guest (the earlier build's CLI has no command for it) and waits until none runs. */
async function stopEngines(context: ScenarioContext): Promise<string> {
  const running = (await context.guest.exec("pgrep -x -a bitwired || true")).trim().replaceAll("\n", "; ");
  await context.guest.exec("pkill -x bitwired; for i in $(seq 50); do pgrep -x bitwired > /dev/null || break; sleep 0.2; done; pgrep -x bitwired > /dev/null && echo still || true");
  return `engines ended in the guest: ${running || "none ran"}`;
}

/** What the earlier build did in a folder, then what this build reads there; the earlier engine is ended before this build opens the folder. */
async function readAfter(context: ScenarioContext, name: string, earlier: string[]): Promise<{ value: string; made: Ran; log: string }> {
  const current = context.config.guest.appPath.replace(/\/[^/]+$/, "");
  const folder = `${ROOT}/${name}`;
  const made = await cli(context, OLDER, folder, earlier);
  const log = [told(`earlier build ${buildLabel(context.config.olderBuildDir ?? "")}`, made), await stopEngines(context)];
  const read = await cli(context, current, folder, ["config", "get", "welcome.version"]);
  log.push(told("this build", read), await stopEngines(context));
  return { value: read.out, made, log: log.join("\n") };
}

async function pushOlderBuild(context: ScenarioContext, from: string): Promise<void> {
  await context.guest.exec(`rm -rf ${ROOT} ${OLDER} && mkdir -p ${ROOT} ${OLDER}`);
  for (const file of ["bitwire", "bitwired"]) await context.guest.push(join(from, file), `${OLDER}/${file}`);
  await context.guest.exec(`chmod +x ${OLDER}/bitwire ${OLDER}/bitwired`);
}

async function stepsMigrated(context: ScenarioContext): Promise<boolean> {
  const unused = await readAfter(context, "unused", ["config", "get", "connections.per_job"]);
  const isUnused = context.record.verify(WEL16.unused, { isMet: unused.made.code === 0 && unused.made.out === "8" && unused.value === "0", observed: unused.log, evidence: [] });
  const changed = await readAfter(context, "changed", ["config", "set", "connections.per_job", "4"]);
  const isChanged = context.record.verify(WEL16.changed, { isMet: changed.made.code === 0 && changed.value === "1", observed: `${changed.log}\n${NOT_RUN}`, evidence: [] });
  return isUnused && isChanged;
}

async function stepsReset(context: ScenarioContext, current: string): Promise<boolean> {
  const folder = `${ROOT}/changed`;
  const all = await cli(context, current, folder, ["config", "reset"]);
  const after = await cli(context, current, folder, ["config", "get", "welcome.version"]);
  const setting = await cli(context, current, folder, ["config", "get", "connections.per_job"]);
  context.record.verify(WEL16.kept, { isMet: all.code === 0 && after.out === "1" && setting.out === "8", observed: `[this build] $ ${all.line}\nexit ${all.code}; stderr: ${all.err || "(empty)"}\n${told("this build", after)}\n${told("this build", setting)}`, evidence: [] });
  const named = await cli(context, current, folder, ["config", "reset", "welcome.version"]);
  const cleared = await cli(context, current, folder, ["config", "get", "welcome.version"]);
  return context.record.verify(WEL16.cleared, { isMet: named.code === 0 && cleared.out === "0", observed: `${told("this build", named)}\n${told("this build", cleared)}`, evidence: [] });
}

async function runWel16(context: ScenarioContext): Promise<boolean> {
  const older = context.config.olderBuildDir;
  if (!older) throw new Error("the harness config names no olderBuildDir: this scenario needs a build from before the welcome mark (main 186f6bd0)");
  const current = context.config.guest.appPath.replace(/\/[^/]+$/, "");
  await pushOlderBuild(context, older);
  const fresh = await cli(context, current, `${ROOT}/fresh`, ["config", "get", "welcome.version"]);
  context.record.verify(WEL16.fresh, { isMet: fresh.code === 0 && fresh.out === "0", observed: `${told("this build", fresh)}\n${await stopEngines(context)}`, evidence: [] });
  const isMigrated = await stepsMigrated(context);
  const isReset = await stepsReset(context, current);
  await stopEngines(context);
  return isMigrated && isReset;
}

export const WELCOME_RULE_SCENARIOS: Scenario[] = [
  { id: "QA-WEL-16", title: "What counts as a data folder already set up (the engine's rule, through the CLI)", checks: Object.values(WEL16), run: runWel16 },
];
