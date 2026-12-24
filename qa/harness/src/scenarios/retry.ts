import { clickDownload } from "../app/screens.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import type { RequestRecord } from "../fixtures/server.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { addThroughDialog, chooseFromRowMenu, openAndType } from "./steps/dialogs.ts";
import { describeRequests, downloadedFile, expectedDigest, fixtureUrl } from "./steps/files.ts";
import { executeOffline } from "../app/offline.ts";
import { engineOf, readCell, UI_BOUND_MS, waitForCell, rowFor, waitForJobIn, waitForProgress, waitForState } from "./steps/jobs.ts";
import { resumeEvidence } from "./steps/resume.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({
  id,
  docRefs,
  expected,
  severityIfFail,
});
const F23 = "FEATURES §F-2.3";
const OUTAGE_MS = 60_000;

async function verifyDigest(context: ScenarioContext, check: CheckSpec, file: { id: string; name: string }) {
  const saved = await downloadedFile(context, file.name);
  const shots = await context.evidence.step("file", await context.launchedApp());
  const isRight = saved.sha256 === expectedDigest(fixtureById(file.id));
  return context.record.verify(check, { isMet: isRight, observed: saved.describe(), evidence: shots });
}

const RTY1 = {
  attempts: spec("1.1", [`${F23}: "A source is retried up to \`retry.max_attempts\` times after its first try (default 10, a range of 0 to 50), so 0 tries it once and 10 sends it at most 11 requests."`, `${F23}: "Exponential backoff with full jitter, base 1 s, cap 5 min."`], "3 requests for the failing source (the try cut at the switch and 2 retries), each gap within its backoff cap", "S2"),
  held: spec("1.2", [`${F23}: "A job that has failed stays \`Failed\` until a person's action retries it"`], "no request between Failed and Retry", "S2"),
  retried: spec("2.1", ['FEATURES §F-3.2: "Retry | Re-queues a `Failed` job, keeping verified progress"'], "requests after Retry start past byte 0; bytes fetched again ≤ 16 MB per connection", "S2"),
  digest: spec("2.2", [], "the file's SHA-256 is the fixture's", "S1"),
};

/**
 * Scores the failing source's requests: one try cut at the switch plus 2 retries. When several of the job's
 * connections were failing at once, FEATURES does not say how they count against the source, so the check is
 * UNCLEAR and carries the engine's own count of job retries (`retrying` log entries).
 */
function scoreAttempts(context: ScenarioContext, records: RequestRecord[], failure: { switchedAt: number; engineRetries: number }) {
  const { switchedAt } = failure;
  const cut = new Set(records.filter((r) => r.at >= switchedAt && r.at - switchedAt <= 100 && r.range !== "bytes=0-0").map((r) => r.connection));
  const retries = records.filter((r) => r.startedAt >= switchedAt);
  const gaps = retries.map((r, index) => r.startedAt - (index === 0 ? switchedAt : (retries[index - 1]?.startedAt ?? 0)));
  const caps = gaps.map((_, index) => Math.min(300_000, 1000 * 2 ** index) + 500);
  const isWithinCaps = gaps.every((gap, index) => gap <= (caps[index] ?? 0));
  const observed = `connections failing within 100 ms of the switch: ${cut.size}; requests after it: ${retries.length} (${retries.map((r) => r.status).join(", ")}); gaps ms: ${gaps.join(", ")} (caps ${caps.join(", ")}); engine log: ${failure.engineRetries} retrying entries before Failed\n${describeRequests(records)}`;
  const isMet = retries.length === 2 && isWithinCaps;
  if (!isMet && cut.size > 1) context.record.unclear(RTY1.attempts, { observed: `${cut.size} of the job's connections were failing at once; FEATURES counts a source's requests but does not say how a segmented job's parallel connections count.\n${observed}`, evidence: [] });
  else context.record.verify(RTY1.attempts, { isMet, observed, evidence: [] });
}

async function setRetries(context: ScenarioContext): Promise<string> {
  await context.guest.exec("~/app/bitwire config set retry.max_attempts 2");
  const settings = await engineOf(context).settings();
  return context.evidence.note("precondition-settings.json", JSON.stringify({ "retry.max_attempts": settings["retry.max_attempts"] }));
}

async function runRty01(context: ScenarioContext): Promise<boolean> {
  const { fixtures, record } = context;
  const app = await context.launchedApp();
  await setRetries(context);
  const path = fixtureById("FX-500").path;
  await addThroughDialog(context, [fixtureUrl("FX-500")], "step1");
  const failed = await waitForState(context, "large.bin", "failed", 120_000);
  const failedAt = Date.now();
  const log = ((await engineOf(context).job(failed.id, ["log"])).log as { entries?: { kind: string }[] } | undefined)?.entries ?? [];
  const engineRetries = log.filter((entry) => entry.kind === "retrying").length;
  scoreAttempts(context, fixtures.requestsFor(path), { switchedAt: fixtures.failingSince ?? failedAt, engineRetries });
  const failedShots = await context.evidence.step("step1-failed", app);
  fixtures.stopFailing();
  const retriedAt = Date.now();
  const quiet = fixtures.requestsFor(path).filter((r) => r.startedAt > failedAt && r.startedAt < retriedAt);
  record.verify(RTY1.held, { isMet: quiet.length === 0, observed: `failed with ${JSON.stringify(failed.error)}; requests while Failed: ${quiet.length}`, evidence: failedShots });
  await chooseFromRowMenu(context, await rowFor(app, "large.bin"), "Retry");
  await waitForState(context, "large.bin", "complete", 120_000);
  const resume = resumeEvidence(fixtures.requestsFor(path), { since: retriedAt, size: fixtureById("FX-500").size });
  record.verify(RTY1.retried, { isMet: resume.isResumed, observed: resume.describe(), evidence: [] });
  return (await verifyDigest(context, RTY1.digest, { id: "FX-500", name: "large.bin" })) && resume.isResumed;
}

const RTY2 = {
  waiting: spec("1.1", [`${F23}: shows as \`Waiting\` with \`retryAt\` ("Waiting · retry in 30 s")`], "State reads \"Waiting · retry in N s\" with N ≤ 30", "S3"),
  quiet: spec("2.1", [`${F23}, Accept: "a \`Retry-After: 30\` reply produces no request to that host for 30 s"`], "the first request after the 503 comes ≥ 30 s after it", "S2"),
  digest: spec("2.2", [], "the file's SHA-256 is the fixture's", "S1"),
};

async function runRty02(context: ScenarioContext): Promise<boolean> {
  const { fixtures, record } = context;
  const path = fixtureById("FX-503").path;
  await openAndType(context, [fixtureUrl("FX-503")]);
  const app = await context.launchedApp();
  fixtures.armBusy();
  await clickDownload(app, 5_000);
  await waitForState(context, "small.bin", "waiting", 10_000);
  const state = (await waitForCell(app, { name: "small.bin", column: "State" }, { pattern: /^Waiting · retry in \d+ s$/, boundMs: UI_BOUND_MS })).text;
  const seconds = Number(/Waiting · retry in (\d+) s/.exec(state)?.[1] ?? Number.NaN);
  const shots = await context.evidence.step("step1-waiting", app);
  record.verify(RTY2.waiting, { isMet: seconds <= 30, observed: `State cell: ${state}`, evidence: shots });
  await waitForState(context, "small.bin", "complete", 90_000);
  const records = fixtures.requestsFor(path);
  const busy = records.find((r) => r.status === 503);
  const next = records.find((r) => busy !== undefined && r.startedAt > busy.at);
  const gap = busy && next ? next.startedAt - busy.at : Number.NaN;
  record.verify(RTY2.quiet, { isMet: gap >= 30_000, observed: `gap ${gap} ms\n${describeRequests(records)}`, evidence: [] });
  return (await verifyDigest(context, RTY2.digest, { id: "FX-503", name: "small.bin" })) && gap >= 30_000;
}

const NET = {
  waiting: spec("2.1", [`${F23}: "Offline, … the job shows as \`Waiting\` with no retry time until the network is back."`], "State reads \"Waiting\" with no retry time", "S3"),
  attempts: spec("3.1", [`${F23}, Accept: "a 60 s network outage consumes zero attempts."`], "no attempt counted during the outage; the job did not fail", "S1"),
  digest: spec("3.2", [], "the file's SHA-256 is the fixture's", "S1"),
};

async function runNet01(context: ScenarioContext): Promise<boolean> {
  const { hypervisor, record } = context;
  const app = await context.launchedApp();
  await addThroughDialog(context, [fixtureUrl("FX-LARGE")], "step1");
  const started = await waitForProgress(context, "large.bin", 0.2, 30_000);
  const downAt = Date.now();
  await hypervisor.setLink(false);
  await waitForJobIn(engineOf(context, context.agent), "large.bin", { label: "state waiting", boundMs: 60_000, isMet: (job) => job.state === "waiting" });
  const state = await executeOffline<string>(context.agent, app.browser.sessionId, { script: readCell.toString(), args: ["large.bin", "State"] });
  const shots = await context.evidence.step("step2-offline");
  record.verify(NET.waiting, { isMet: state === "Waiting", observed: `State cell: ${JSON.stringify(state)}`, evidence: shots });
  await new Promise((resolve) => setTimeout(resolve, Math.max(0, downAt + OUTAGE_MS - Date.now())));
  await hypervisor.setLink(true);
  const upAt = Date.now();
  await waitForState(context, "large.bin", "complete", 180_000);
  const job = await engineOf(context).job(started.id, ["log"]);
  const entries = ((job.log as { entries?: { at: number; kind: string }[] } | undefined)?.entries ?? []);
  const during = entries.filter((entry) => entry.at * 1000 >= downAt && entry.at * 1000 <= upAt);
  const hasAttempt = during.some((entry) => entry.kind === "retrying" || entry.kind === "failed");
  record.verify(NET.attempts, { isMet: !hasAttempt, observed: `log during the outage:\n${JSON.stringify(during, null, 1)}`, evidence: [] });
  return (await verifyDigest(context, NET.digest, { id: "FX-LARGE", name: "large.bin" })) && !hasAttempt;
}

export const RETRY_SCENARIOS: Scenario[] = [
  { id: "QA-RTY-01", title: "A failed download is retried by the person", checks: Object.values(RTY1), run: runRty01 },
  { id: "QA-RTY-02", title: "A busy server asks Bitwire to wait", checks: Object.values(RTY2), run: runRty02 },
  { id: "QA-NET-01", title: "The network drops for a minute", checks: Object.values(NET), run: runNet01 },
];
