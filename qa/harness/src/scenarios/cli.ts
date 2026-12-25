import { waitForMainWindow } from "../app/screens.ts";
import type { JobView } from "../guest/engine.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { describeCli, runCli, type CliResult } from "./steps/cli.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl, partFiles } from "./steps/files.ts";
import { engineOf, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const F52 = "FEATURES §F-5.2";
const CONV = `${F52} Conventions`;
const CMDS = `${F52} Commands`;

const CLI1 = {
  noSpawn: spec("1.1", [`${CONV}, Engine unavailable: "With \`--no-spawn\` and no engine: \`error: Bitwire engine isn't running.\` / \`hint: run the command without --no-spawn to start it.\`, exit \`3\`"`], "exit 3; stderr is exactly those two lines; stdout empty", "S3"),
  added: spec("2.1", [`${CMDS}, add: "\`Added 01HF8Q2K  big.iso  4.4 GiB → ~/iso  [night]\`"`, `${CONV}, Units: "Output uses IEC units"`], "exit 0; one line: Added, the job's 8-character id, small.bin, an IEC size, → and the folder", "S3"),
  skipped: spec("2.2", [`${CMDS}, add: "otherwise \`--on-duplicate skip|add|replace\`, default \`skip\`, printing \`Skipped big.iso (already 01HF8Q2K)\` with exit \`0\`"`], "exit 0; `Skipped small.bin (already <id>)`; no second job", "S3"),
  empty: spec("3.1", [`${CMDS}, ls: "Non-terminal jobs by default … No rows: \`No downloads.\` on stderr, empty stdout"`], "with only a completed job: stdout empty, stderr `No downloads.`", "S3"),
  all: spec("3.2", [`${CMDS}, ls: "\`--all\` adds history … Columns \`ID\` (the shortest prefix unique among all jobs, at least 8 characters, as every printed id is), \`NAME\`, \`SIZE\`, \`PROGRESS\`, \`SPEED\`, \`ETA\`, \`STATE\`"`], "exit 0; header ID NAME SIZE PROGRESS SPEED ETA STATE; a row with the job's 8-character id and small.bin", "S3"),
  shown: spec("3.3", [`${CMDS}, show: "\`show <id>\` Detail pane sections as text: Overview, Sources, Connections, Checksums, Request (names only: \`(values hidden)\` for headers, \`(hidden)\` after a sign-in's scheme), and the last 20 log lines; an empty section reads \`none\`"`], "exit 0; stdout names small.bin and has the sections Overview, Sources, Connections, Checksums and Request", "S3"),
  control: spec("4.1", [`${CMDS}, pause/resume: "One line per job: \`Paused 01HF8Q2K big.iso\`"`, `${F52}: "\`bitwire pause 01HF8...         # ULID or unique prefix\`"`], "resume by 8-character prefix starts the paused job; pause prints `Paused <id> large.bin` (the id a prefix of the job's, at least 8 characters), exit 0, and the job is Paused", "S2"),
  refuse: spec("5.1", [`${CONV}, Confirmations: "Off a TTY without \`--yes\`: \`error: refusing to {action} without --yes\`, exit \`2\`"`], "exit 2; stderr `error: refusing to … without --yes`; the job still listed", "S2"),
  removed: spec("5.2", [`${CMDS}, rm: "incomplete jobs require \`--cancel\`, which deletes partial data"`], "exit 0; the job gone from the engine; no part file left", "S2"),
  unknown: spec("6.1", [`${F52}, bitwire config: "An unknown key exits \`2\` with \`hint: run 'bitwire config show' to list the settings.\`"`], "exit 2; that hint line on stderr", "S3"),
  invalid: spec("6.2", [`${CMDS}, config: "Invalid value: \`error: invalid value 'x' for resume.on_remote_change\` / \`hint: expected one of restart, fail, trust\`, exit \`2\`"`], "exit 2; stderr is exactly those two lines", "S3"),
  kept: spec("6.3", [`${F52}: "\`bitwire config set connections.per_job 12\`"`, `${F52}, bitwire config: "\`config get <key>\` The value alone"`], "set exits 0; get prints `12` alone", "S2"),
  limit: spec("7.1", [`${F52}: "\`bitwire limit 10M              # global\`"`, `${CMDS}, limit: "\`limit 5M\` sets 5 MB/s; \`off\` clears"`, 'FEATURES §F-5.1 Status bar: "The control reads \\"Speed limit: 5 MB/s\\" or \\"Speed limit: Unlimited\\" … The control follows `engine.limits`."', "FEATURES §F-2.4: the change applies within 1 s"], "after `limit 5M` the window's status bar reads Speed limit: 5 MB/s, and after `limit off` Speed limit: Unlimited, each within 1 s", "S2"),
};

async function note(context: ScenarioContext, label: string, results: CliResult[]): Promise<string[]> {
  return [await context.evidence.note(`${label}.txt`, results.map(describeCli).join("\n\n"))];
}

function jobByInput(context: ScenarioContext, input: string, boundMs: number): Promise<JobView> {
  return waitFor(`job for ${input}`, boundMs, async () => (await engineOf(context).jobs()).find((job) => job.input === input));
}

async function stepNoSpawn(context: ScenarioContext): Promise<void> {
  const result = await runCli(context, ["--no-spawn", "config", "show"]);
  const expected = "error: Bitwire engine isn't running.\nhint: run the command without --no-spawn to start it.\n";
  const isMet = result.code === 3 && result.stderr === expected && result.stdout === "";
  context.record.verify(CLI1.noSpawn, { isMet, observed: describeCli(result), evidence: await note(context, "step1-no-spawn", [result]) });
}

async function stepAdd(context: ScenarioContext): Promise<JobView> {
  const url = fixtureUrl("FX-SMALL");
  const added = await runCli(context, ["add", url]);
  const job = await jobByInput(context, url, 10_000);
  await waitForState(context, "small.bin", "complete", 30_000);
  const id = job.id.slice(0, 8);
  const pattern = new RegExp(`^Added ${id}  small\\.bin  \\d+(\\.\\d+)? (B|KiB|MiB)  → \\S.*\\n$`);
  const isAdded = added.code === 0 && pattern.test(added.stdout);
  context.record.verify(CLI1.added, { isMet: isAdded, observed: `${describeCli(added)}\nexpected id ${id}`, evidence: await note(context, "step2-add", [added]) });
  const again = await runCli(context, ["add", url]);
  const count = (await engineOf(context).jobs()).filter((candidate) => candidate.input === url).length;
  const isSkipped = again.code === 0 && again.stdout.trim() === `Skipped small.bin (already ${id})` && count === 1;
  context.record.verify(CLI1.skipped, { isMet: isSkipped, observed: `${describeCli(again)}\njobs for the link: ${count}`, evidence: await note(context, "step2-again", [again]) });
  return job;
}

/** With no `bitwire add`, the download `ls` and `show` read is added in the window, by the add dialog. */
async function seedSmall(context: ScenarioContext): Promise<JobView> {
  const url = fixtureUrl("FX-SMALL");
  await addThroughDialog(context, [url], "step2-seed");
  const job = await jobByInput(context, url, 10_000);
  await waitForState(context, "small.bin", "complete", 30_000);
  return job;
}

async function stepShow(context: ScenarioContext, job: JobView): Promise<void> {
  const shown = await runCli(context, ["show", job.id.slice(0, 8)]);
  const sections = ["Overview", "Sources", "Connections", "Checksums", "Request"];
  const lines = shown.stdout.split("\n").map((line) => line.trim());
  const missing = sections.filter((name) => !lines.some((line) => line.startsWith(name)));
  const isMet = shown.code === 0 && shown.stdout.includes("small.bin") && missing.length === 0;
  const observed = `${describeCli(shown)}\nsections not found at a line's start: ${missing.join(", ") || "none"}`;
  context.record.verify(CLI1.shown, { isMet, observed, evidence: await note(context, "step3-show", [shown]) });
}

async function stepList(context: ScenarioContext, job: JobView): Promise<void> {
  const plain = await runCli(context, ["ls"]);
  const isEmpty = plain.stdout === "" && plain.stderr === "No downloads.\n";
  context.record.verify(CLI1.empty, { isMet: isEmpty, observed: describeCli(plain), evidence: await note(context, "step3-ls", [plain]) });
  const all = await runCli(context, ["ls", "--all"]);
  const [header = "", ...rows] = all.stdout.split("\n").filter((line) => line.trim());
  const isHeader = header.trim().split(/\s+/).join(" ") === "ID NAME SIZE PROGRESS SPEED ETA STATE";
  const hasRow = rows.some((row) => row.startsWith(job.id.slice(0, 8)) && row.includes("small.bin"));
  context.record.verify(CLI1.all, { isMet: all.code === 0 && isHeader && hasRow, observed: describeCli(all), evidence: await note(context, "step3-ls-all", [all]) });
}

/** Whether a job command's line is `{verb} {id} {name}`, the id a prefix of the job's of at least 8 characters. */
function isJobLine(result: CliResult, verb: string, job: JobView): boolean {
  const match = new RegExp(`^${verb} (\\S{8,}) ${job.name.replace(".", "\\.")}\\n$`).exec(result.stdout);
  return result.code === 0 && match !== null && job.id.startsWith(match[1] ?? "-");
}

/** With no `bitwire add`, the download the job commands act on is added in the window while it downloads. */
async function seedLarge(context: ScenarioContext): Promise<JobView> {
  const url = fixtureUrl("FX-LARGE");
  await addThroughDialog(context, [url], "step4-seed");
  const job = await jobByInput(context, url, 10_000);
  await waitForState(context, "large.bin", "downloading", 10_000);
  return job;
}

/** Pauses the downloading job, resumes it, and pauses it again, all by the 8-character prefix. */
async function stepControlSeeded(context: ScenarioContext, job: JobView): Promise<void> {
  const id = job.id.slice(0, 8);
  const first = await runCli(context, ["pause", id]);
  const isFirstPaused = await waitForState(context, "large.bin", "paused", 5_000).then(() => true, () => false);
  const resumed = await runCli(context, ["resume", id]);
  const isRunning = await waitFor("large.bin running", 10_000, async () => {
    const state = (await engineOf(context).job(job.id)).state;
    return state !== "paused" && state !== "queued" ? true : undefined;
  }).catch(() => false);
  const paused = await runCli(context, ["pause", id]);
  const isPaused = await waitForState(context, "large.bin", "paused", 5_000).then(() => true, () => false);
  const isMet = isJobLine(first, "Paused", job) && isFirstPaused && isRunning && isJobLine(paused, "Paused", job) && isPaused;
  const observed = `${describeCli(first)}\npaused: ${isFirstPaused}\n\n${describeCli(resumed)}\nrunning after resume: ${isRunning}\n\n${describeCli(paused)}\npaused after: ${isPaused}`;
  context.record.verify(CLI1.control, { isMet, observed, evidence: await note(context, "step4-control", [first, resumed, paused]) });
}

async function stepControl(context: ScenarioContext): Promise<JobView> {
  const url = fixtureUrl("FX-LARGE");
  const added = await runCli(context, ["add", "--paused", url]);
  const job = await jobByInput(context, url, 10_000);
  await waitForState(context, "large.bin", "paused", 10_000);
  const id = job.id.slice(0, 8);
  const resumed = await runCli(context, ["resume", id]);
  const isRunning = await waitFor("large.bin running", 10_000, async () => {
    const state = (await engineOf(context).job(job.id)).state;
    return state !== "paused" && state !== "queued" ? true : undefined;
  }).catch(() => false);
  const paused = await runCli(context, ["pause", id]);
  const isPaused = await waitForState(context, "large.bin", "paused", 5_000).then(() => true, () => false);
  const isMet = isRunning && paused.code === 0 && paused.stdout.trim() === `Paused ${id} large.bin` && isPaused;
  const observed = `${describeCli(added)}\n\n${describeCli(resumed)}\nrunning after resume: ${isRunning}\n\n${describeCli(paused)}\npaused after: ${isPaused}`;
  context.record.verify(CLI1.control, { isMet, observed, evidence: await note(context, "step4-control", [added, resumed, paused]) });
  return job;
}

async function stepRemove(context: ScenarioContext, job: JobView): Promise<void> {
  const id = job.id.slice(0, 8);
  const refused = await runCli(context, ["rm", id]);
  const isListed = (await engineOf(context).jobs()).some((candidate) => candidate.id === job.id);
  const isRefused = refused.code === 2 && /^error: refusing to .+ without --yes\n$/.test(refused.stderr) && isListed;
  context.record.verify(CLI1.refuse, { isMet: isRefused, observed: `${describeCli(refused)}\nstill listed: ${isListed}`, evidence: await note(context, "step5-refused", [refused]) });
  const removed = await runCli(context, ["rm", "--yes", "--cancel", id]);
  const isGone = await waitFor("job gone", 5_000, async () => ((await engineOf(context).jobs()).some((j) => j.id === job.id) ? undefined : true)).catch(() => false);
  const parts = await partFiles(context, "large.bin");
  context.record.verify(CLI1.removed, { isMet: removed.code === 0 && isGone && parts.length === 0, observed: `${describeCli(removed)}\ngone: ${isGone}; part files: ${parts.join(", ") || "none"}`, evidence: await note(context, "step5-removed", [removed]) });
}

async function stepConfig(context: ScenarioContext): Promise<void> {
  const unknown = await runCli(context, ["config", "set", "no.such.key", "1"]);
  const isUnknown = unknown.code === 2 && unknown.stderr.includes("hint: run 'bitwire config show' to list the settings.\n");
  context.record.verify(CLI1.unknown, { isMet: isUnknown, observed: describeCli(unknown), evidence: await note(context, "step6-unknown", [unknown]) });
  const invalid = await runCli(context, ["config", "set", "resume.on_remote_change", "x"]);
  const expected = "error: invalid value 'x' for resume.on_remote_change\nhint: expected one of restart, fail, trust\n";
  context.record.verify(CLI1.invalid, { isMet: invalid.code === 2 && invalid.stderr === expected, observed: describeCli(invalid), evidence: await note(context, "step6-invalid", [invalid]) });
  const set = await runCli(context, ["config", "set", "connections.per_job", "12"]);
  const got = await runCli(context, ["config", "get", "connections.per_job"]);
  context.record.verify(CLI1.kept, { isMet: set.code === 0 && got.code === 0 && got.stdout === "12\n", observed: `${describeCli(set)}\n\n${describeCli(got)}`, evidence: await note(context, "step6-kept", [set, got]) });
}

/** The status bar's speed limit text as the window shows it, waited for up to the bound. */
async function waitForLimitText(context: ScenarioContext, text: string, boundMs: number): Promise<{ shown: string; afterMs: number }> {
  const app = await context.launchedApp();
  const started = Date.now();
  let shown = "";
  const read = async () => {
    shown = await app.browser.execute(() => /Speed limit: [^\n]*/.exec(document.body.innerText)?.[0] ?? "");
    return shown === text ? true : undefined;
  };
  await waitFor(text, boundMs, read).catch(() => undefined);
  return { shown, afterMs: Date.now() - started };
}

async function stepLimit(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  const set = await runCli(context, ["limit", "5M"]);
  const limited = await waitForLimitText(context, "Speed limit: 5 MB/s", 1_000);
  const shots = await context.evidence.step("step7-limited", app);
  const off = await runCli(context, ["limit", "off"]);
  const cleared = await waitForLimitText(context, "Speed limit: Unlimited", 1_000);
  shots.push(...(await context.evidence.step("step7-unlimited", app)));
  const isMet = set.code === 0 && off.code === 0 && limited.shown === "Speed limit: 5 MB/s" && cleared.shown === "Speed limit: Unlimited";
  const observed = `${describeCli(set)}\nstatus bar: "${limited.shown}" after ${limited.afterMs} ms\n\n${describeCli(off)}\nstatus bar: "${cleared.shown}" after ${cleared.afterMs} ms`;
  context.record.verify(CLI1.limit, { isMet, observed, evidence: [...shots, ...(await note(context, "step7-limit", [set, off]))] });
}

/** Whether the CLI has a subcommand: its `--help` succeeds (an unknown one is a usage error, exit 2). */
async function commandsMissing(context: ScenarioContext, names: string[]): Promise<{ missing: string[]; shown: CliResult[] }> {
  const shown: CliResult[] = [];
  for (const name of names) shown.push(await runCli(context, [name, "--help"]));
  return { missing: names.filter((_, index) => shown[index]?.code !== 0), shown };
}

const STATUS = `${F52}: "Of these, \`config\`, \`ls\`, \`show\`, \`pause\`, \`resume\`, \`retry\`, \`rm\`, \`mv\`, and \`limit\` are built; the others are not yet (see [TODO](TODO.md)): until they are, \`bitwire\` refuses them as unrecognized subcommands, exit \`2\`."`;

/**
 * A missing command's checks are NOT BUILT while F-5.2's status clause stands and the CLI refuses the command with
 * exit 2 as that clause says (P-42); any other refusal is a FAIL at S2, since the command's whole use is gone.
 */
async function recordMissing(context: ScenarioContext, found: { missing: string[]; shown: CliResult[] }): Promise<void> {
  const said = await note(context, "commands", found.shown);
  const owned: [string, CheckSpec[]][] = [["add", [CLI1.added, CLI1.skipped]], ["ls", [CLI1.empty, CLI1.all]], ["show", [CLI1.shown]], ["pause", [CLI1.control]], ["resume", [CLI1.control]], ["rm", [CLI1.refuse, CLI1.removed]], ["limit", [CLI1.limit]]];
  const recorded = new Set<string>();
  for (const [name, specs] of owned) {
    const result = found.shown.find((shown) => shown.command === `bitwire ${name} --help`);
    if (!found.missing.includes(name) || result === undefined) continue;
    const observed = `\`bitwire ${name}\` is not built:\n\n${describeCli(result)}`;
    for (const check of specs.filter((c) => !recorded.has(c.id))) {
      const docked = { ...check, docRefs: [...check.docRefs, STATUS], severityIfFail: "S2" as const };
      if (result.code === 2) context.record.notBuilt(docked, { observed, evidence: said });
      else context.record.verify(docked, { isMet: false, observed: `${observed}\n\nthe status clause says exit 2`, evidence: said });
      recorded.add(check.id);
    }
  }
}

/** The downloads steps: each runs when its commands are built; a check left without its download is BLOCKED. */
async function stepsWithJobs(context: ScenarioContext, isMissing: (name: string) => boolean): Promise<void> {
  const isReading = !isMissing("ls") || !isMissing("show");
  const small = isMissing("add") ? (isReading ? await seedSmall(context) : undefined) : await stepAdd(context);
  if (small !== undefined && !isMissing("ls")) await stepList(context, small);
  if (small !== undefined && !isMissing("show")) await stepShow(context, small);
  if (!isMissing("pause") && !isMissing("resume")) await stepsControl(context, isMissing);
  const reason = "step 4 failed: `bitwire pause` or `bitwire resume` does not exist";
  context.record.blockRemaining([CLI1.empty, CLI1.all, CLI1.shown, CLI1.control, CLI1.refuse, CLI1.removed], reason);
}

/** Steps 4 and 5: the paused download is made by `bitwire add --paused`, or, with no `add`, added in the window. */
async function stepsControl(context: ScenarioContext, isMissing: (name: string) => boolean): Promise<void> {
  let large: JobView;
  if (isMissing("add")) {
    large = await seedLarge(context);
    await stepControlSeeded(context, large);
  } else large = await stepControl(context);
  if (!isMissing("rm")) await stepRemove(context, large);
}

async function runCli01(context: ScenarioContext): Promise<boolean> {
  await stepNoSpawn(context);
  const found = await commandsMissing(context, ["add", "ls", "show", "pause", "resume", "rm", "limit"]);
  await recordMissing(context, found);
  const isMissing = (name: string) => found.missing.includes(name);
  await stepsWithJobs(context, isMissing);
  await stepConfig(context);
  if (!isMissing("limit")) await stepLimit(context);
  // P-42: a command the status clause says is not built does not keep the goal from being reached.
  return context.record.checks.every((check) => check.verdict === "PASS" || check.verdict === "NOT BUILT");
}

export const CLI_SCENARIOS: Scenario[] = [
  { id: "QA-CLI-01", title: "Drive downloads and settings from the command line", checks: Object.values(CLI1), run: runCli01 },
];
