import type { JobView } from "../guest/engine.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { describeCli, runCli, type CliResult } from "./steps/cli.ts";
import { fixtureUrl } from "./steps/files.ts";
import { engineOf, waitForProgress } from "./steps/jobs.ts";
import { addLink, configSet, describeAll, describeJob, directConnections, logLines, manualProxy, prepareProxies, startServer, stopServer, type Server } from "./steps/proxy.ts";

const F25 = "FEATURES §F-2.5 Proxies";
const WORDS = '#294: a job\'s failure goes to that job\'s own log and its `error.message`: "request to <target host> failed: …", with the proxy failure\'s text (`the proxy could not be reached`, `the proxy would not connect: it answered 403`, …); ARCHITECTURE job log: "`retrying` | warning | The attempt failed and waits for the next | `error`, `message`, `retryAt`"';
const UNREACHABLE = '#294: "`network` / `proxy_unreachable`: the proxy can\'t be reached or goes silent."; as Engineering gave it: retried, never direct';
const REFUSED = '#294: "`network` / `proxy_refused`: the proxy won\'t connect, answers past its bound, or doesn\'t speak its protocol. Some refusals are fatal: a 403 to CONNECT; SOCKS5 0x02, 0x07, or 0x08; or a SOCKS5 method Bitwire did not offer. 502–504 and the other SOCKS5 refusals are retried"';
const CONFLICT = '#294: "Manual mode is refused while the host or port is missing, and a port on the Fetch standard\'s blocked-port list is refused."';
const PORT = '#294: "The blocked-port reason reads "proxy.manual.port is on the blocked-port list", and a refused bypass entry is named by its place ("proxy.bypass entry 2 is not a host, …"): a refusal names a value by its key and a list entry by its place, never what it holds"';
const UNSPECIFIED = `${F25}: "A link or redirect to an unspecified address (\`0.0.0.0\`, \`::\`), which names no host, is refused: at the add as a link Bitwire can't download"`;

const NEXT = 'FEATURES §F-2.5 Proxies: "A changed proxy setting applies from each download\'s next request"';
const PROBE = 'FEATURES §F-5.1 Add dialog: "Probe failed | Row status, error | Status column; reason on the second line: … else the engine\'s reason | "Failed"" and "with only links that can\'t be downloaded, "None of these links can be downloaded yet.""';
const NONE_YET = "None of these links can be downloaded yet.";

const HTTP: Server = { kind: "http", port: 3128 };
const RETRIED: Server = { kind: "socks-refuse", port: 1081, extra: "5" };
const FATAL: Server = { kind: "socks-refuse", port: 1082, extra: "2" };
/** The words #294 gives for the two failures, as a job's log carries them while it retries (the detail is named once it has failed). */
const GONE = "the proxy could not be reached";
const WONT = "the proxy would not connect";
const LARGE = fixtureUrl("FX-LARGE");
const BLOCKED_PORT = "proxy.manual.port is on the blocked-port list";
const SECRET_ENTRY = "not a host!";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });

const PRX3 = {
  unreachable: spec("1.1", [UNREACHABLE, WORDS], "the HTTP proxy stopped under a running download: within 20 s the download's log has a `retrying` entry saying that the proxy could not be reached, it is neither complete nor failed, and no connection went to the fixture server itself", "S1"),
  resumes: spec("1.2", [UNREACHABLE], "once the proxy runs again the download goes on within 60 s: its bytes grow, the proxy logs a new request for it, and nothing went direct", "S2"),
  retried: spec("2.1", [REFUSED, NEXT, WORDS], "the setting changed to a SOCKS5 proxy that answers reply 5 (connection refused), and the connection in use cut: the download's log has a `retrying` entry saying that the proxy would not connect; 10 s later it is still not failed, the proxy was asked more than once, and nothing went direct", "S2"),
  fatal: spec("3.1", [REFUSED, NEXT], "the setting changed to a SOCKS5 proxy that answers reply 2 (not allowed): within 60 s the download is failed, its error names proxy_refused, and nothing went direct", "S2"),
  dialog: spec("4.1", [PROBE], `with that proxy still set, a new link in the add dialog shows a Failed row and "${NONE_YET}", Download adds nothing, and nothing goes direct (the row's reason is recorded)`, "S2"),
};

const PRX4 = {
  conflict: spec("1.1", [CONFLICT], "proxy.mode manual with no host or port set is refused: a nonzero exit, a message naming proxy.manual.host or proxy.manual.port, and proxy.mode stays system", "S2"),
  port: spec("2.1", [PORT], `proxy.manual.port 25 is refused with "${BLOCKED_PORT}", and that reason does not hold 25 (the CLI's own first line repeats what was typed)`, "S3"),
  entry: spec("2.2", [PORT], `a bypass list whose second entry is "${SECRET_ENTRY}" is refused with "proxy.bypass entry 2", and that reason does not hold the entry`, "S3"),
  unspecified: spec("3.1", [UNSPECIFIED], "adding http://0.0.0.0/a.bin and http://[::]/a.bin in the add dialog adds nothing: Download does not close the dialog, and no download is made for either (what the dialog says is recorded)", "S2"),
};

/** The engine's reason in a refused `config set`: the line after the CLI's own "error: invalid value '…' for key". */
const reason = (result: CliResult) => result.stderr.split("\n").filter((line) => !line.startsWith("error: invalid value")).join("\n");
/** Everything the engine says of a job, its log included: a download that waits to retry has no `error`. */
const whole = (job: JobView | undefined) => JSON.stringify(job ?? null);
const errorOf = (job: JobView | undefined) => JSON.stringify(job?.error ?? null);
const readJob = async (context: ScenarioContext, link: string) => (await engineOf(context).jobs()).find((job) => job.input === link);

type Held = { job: JobView | undefined; direct: number; isWaiting: boolean; observed: string };

/** The job with its log (`job.get`), where a download that waits to retry keeps its reason (ARCHITECTURE: the `retrying` entry). */
async function withLog(context: ScenarioContext): Promise<JobView | undefined> {
  const job = await readJob(context, LARGE);
  return job ? engineOf(context).job(job.id, ["log"]) : undefined;
}

/** Reads the large download once its log names `word`, or after the bound, with what went direct since `before`. */
async function heldWith(context: ScenarioContext, word: string, bound: { ms: number; before: number }): Promise<Held> {
  const job = await waitFor(`a log entry naming ${word}`, bound.ms, async () => {
    const now = await withLog(context);
    return whole(now).includes(word) ? now : undefined;
  }).catch(() => withLog(context));
  const direct = (await directConnections(context)) - bound.before;
  const isWaiting = job !== undefined && job.state !== "complete" && job.state !== "failed";
  const entries = (job?.log as { entries?: unknown[] } | undefined)?.entries ?? [];
  const log = entries.length > 0 ? entries.slice(-2).map((entry) => `  ${JSON.stringify(entry)}`).join("\n") : "  (no entries)";
  return { job, direct, isWaiting, observed: `${describeJob(job)}; retryAt: ${String(job?.retryAt ?? "none")}\nthe last entries of its log:\n${log}\ndirect connections to the fixture server: ${direct}` };
}

/** Steps 1.1 and 1.2 of QA-PRX-03: the proxy stops under a running download, then runs again. */
async function stepUnreachable(context: ScenarioContext): Promise<boolean> {
  const set = await configSet(context, manualProxy("http", HTTP.port));
  const added = await addLink(context, LARGE);
  await waitForProgress(context, "large.bin", 0.02, 30_000);
  const before = await directConnections(context);
  await stopServer(context, HTTP);
  const held = await heldWith(context, GONE, { ms: 20_000, before });
  const isUnreachable = set.every((result) => result.code === 0) && held.isWaiting && whole(held.job).includes(GONE) && held.direct === 0;
  context.record.verify(PRX3.unreachable, { isMet: isUnreachable, observed: `${added}\nthe proxy stopped at ${String(held.job?.completedBytes)} bytes or earlier; within 20 s: ${held.observed}`, evidence: [] });
  const asked = (await logLines(context, HTTP)).length;
  const bytes = held.job?.completedBytes ?? 0;
  await startServer(context, HTTP);
  const job = await waitFor("the download going on", 60_000, async () => {
    const now = await readJob(context, LARGE);
    return now !== undefined && now.completedBytes > bytes ? now : undefined;
  }).catch(() => readJob(context, LARGE));
  const lines = (await logLines(context, HTTP)).slice(asked);
  const direct = (await directConnections(context)) - before;
  const isResumed = job !== undefined && job.completedBytes > bytes && lines.some((line) => line.endsWith(` ${LARGE}`)) && direct === 0;
  context.record.verify(PRX3.resumes, { isMet: isResumed, observed: `bytes before: ${bytes}\n${describeJob(job)}\nnew lines in the proxy's log: ${lines.length}\ndirect connections to the fixture server: ${direct}`, evidence: [] });
  return isUnreachable && isResumed;
}

/** Steps 2 and 3: the same download's next requests meet a proxy that refuses for now, then one that refuses for good. */
async function stepRefused(context: ScenarioContext): Promise<boolean> {
  const before = await directConnections(context);
  const first = await configSet(context, [["proxy.manual.port", String(RETRIED.port)], ["proxy.manual.type", "socks5"]]);
  await stopServer(context, HTTP);
  const held = await heldWith(context, WONT, { ms: 40_000, before });
  await new Promise((resolve) => setTimeout(resolve, 10_000));
  const asked = await logLines(context, RETRIED);
  const later = await readJob(context, LARGE);
  const isRetried = first.every((result) => result.code === 0) && held.isWaiting && later?.state !== "failed" && whole(held.job).includes(WONT) && asked.length > 1 && held.direct === 0;
  context.record.verify(PRX3.retried, { isMet: isRetried, observed: `${describeAll(first)}\n${held.observed}\n10 s later: ${describeJob(later)}\nthe proxy was asked ${asked.length} time(s)`, evidence: [] });
  const second = await configSet(context, [["proxy.manual.port", String(FATAL.port)]]);
  const job = await waitFor("the download failed", 60_000, async () => {
    const now = await readJob(context, LARGE);
    return now?.state === "failed" ? now : undefined;
  }).catch(() => readJob(context, LARGE));
  const direct = (await directConnections(context)) - before;
  const isFatal = second[0]?.code === 0 && job?.state === "failed" && errorOf(job).includes("proxy_refused") && direct === 0;
  context.record.verify(PRX3.fatal, { isMet: isFatal, observed: `${describeAll(second)}\n${describeJob(job)}\nthe proxy was asked ${(await logLines(context, FATAL)).length} time(s)\ndirect connections to the fixture server: ${direct}`, evidence: [] });
  return isRetried && isFatal;
}

async function runPrx03(context: ScenarioContext): Promise<boolean> {
  await context.launchedApp();
  await prepareProxies(context);
  for (const server of [HTTP, RETRIED, FATAL]) await startServer(context, server);
  const isUnreachable = await stepUnreachable(context);
  const isRefused = await stepRefused(context);
  const before = await directConnections(context);
  const link = fixtureUrl("FX-TINY");
  const said = await addLink(context, link);
  const job = await readJob(context, link);
  const direct = (await directConnections(context)) - before;
  const isKept = said.includes(" Failed ") && said.includes(NONE_YET) && said.includes("stayed open") && job === undefined && direct === 0;
  context.record.verify(PRX3.dialog, { isMet: isKept, observed: `${said}\n${describeJob(job)}\ndirect connections to the fixture server: ${direct}`, evidence: await context.evidence.step("step4-dialog", await context.launchedApp()) });
  return isUnreachable && isRefused && isKept;
}

async function runPrx04(context: ScenarioContext): Promise<boolean> {
  await context.launchedApp();
  const [mode] = await configSet(context, [["proxy.mode", "manual"]]);
  const kept = await runCli(context, ["config", "get", "proxy.mode"]);
  const isConflict = mode !== undefined && mode.code !== 0 && (mode.stderr.includes("proxy.manual.host") || mode.stderr.includes("proxy.manual.port")) && kept.stdout.trim() === "system";
  context.record.verify(PRX4.conflict, { isMet: isConflict, observed: describeAll([...(mode ? [mode] : []), kept]), evidence: [] });
  const [port, entry] = await configSet(context, [["proxy.manual.port", "25"], ["proxy.bypass", `a.example, ${SECRET_ENTRY}`]]);
  const isPort = port !== undefined && port.code !== 0 && reason(port).includes(BLOCKED_PORT) && !reason(port).includes("25");
  context.record.verify(PRX4.port, { isMet: isPort, observed: port ? describeCli(port) : "(not run)", evidence: [] });
  const isEntry = entry !== undefined && entry.code !== 0 && reason(entry).includes("proxy.bypass entry 2") && !reason(entry).includes(SECRET_ENTRY);
  context.record.verify(PRX4.entry, { isMet: isEntry, observed: entry ? describeCli(entry) : "(not run)", evidence: [] });
  const links = ["http://0.0.0.0/a.bin", "http://[::]/a.bin"];
  const adds = [await addLink(context, links[0] ?? ""), await addLink(context, links[1] ?? "")];
  const jobs = (await engineOf(context).jobs()).filter((job) => links.includes(job.input));
  const isRefused = adds.every((said) => said.includes("stayed open")) && jobs.length === 0;
  context.record.verify(PRX4.unspecified, { isMet: isRefused, observed: `${adds.join("\n")}\ndownloads made for them: ${jobs.length}`, evidence: [] });
  return isConflict && isPort && isEntry && isRefused;
}

export const PROXY_FAILURE_SCENARIOS: Scenario[] = [
  { id: "QA-PRX-03", title: "A manual proxy that is not there, and one that refuses", checks: Object.values(PRX3), run: runPrx03 },
  { id: "QA-PRX-04", title: "Proxy settings and links the engine refuses, in its own words", checks: Object.values(PRX4), run: runPrx04 },
];
