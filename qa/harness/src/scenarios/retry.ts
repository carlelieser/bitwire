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
  attempts: spec("1.1", ['P-32, FEATURES F-2.3: "A download tries a failing source again up to `retry.max_attempts` times after its first try … a try may use several connections at once (F-2.1), and those failing together are one failed try."', `${F23}: "Exponential backoff with full jitter, base 1 s, cap 5 min."`], "the engine tries again exactly 2 times before Failed (its `retrying` log entries), each wait within its backoff cap; the request count is recorded, not scored (P-32)", "S2"),
  held: spec("1.2", [`${F23}: "A job that has failed stays \`Failed\` until a person's action retries it"`], "no request between Failed and Retry", "S2"),
  retried: spec("2.1", ['FEATURES §F-3.2: "Retry | Re-queues a `Failed` job, keeping verified progress"'], "requests after Retry start past byte 0; bytes fetched again ≤ 16 MB per connection", "S2"),
  digest: spec("2.2", [], "the file's SHA-256 is the fixture's", "S1"),
};

type RetryEntry = { at: number; retryAt?: number };

/**
 * Scores the job's tries (P-32): the engine's `retrying` entries before Failed must number 2, each wait (retryAt
 * minus the entry's time, whole seconds) within full-jitter backoff's cap of 2^k s for the k-th retry, plus 1 s for
 * the rounding. The fixture server's requests are recorded as evidence only.
 */
function scoreAttempts(context: ScenarioContext, records: RequestRecord[], failure: { switchedAt: number; retries: RetryEntry[] }) {
  const waits = failure.retries.map((entry) => (entry.retryAt ?? Number.NaN) - entry.at);
  const caps = waits.map((_, index) => Math.min(300, 2 ** index) + 1);
  const isWithinCaps = waits.every((wait, index) => wait >= 0 && wait <= (caps[index] ?? 0));
  const after = records.filter((r) => r.startedAt >= failure.switchedAt);
  const observed = `engine retries before Failed: ${failure.retries.length}; waits s: ${waits.join(", ")} (caps ${caps.join(", ")})\nrequests after the failure began (not scored): ${after.length}\n${describeRequests(records)}`;
  context.record.verify(RTY1.attempts, { isMet: failure.retries.length === 2 && isWithinCaps, observed, evidence: [] });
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
  const log = ((await engineOf(context).job(failed.id, ["log"])).log as { entries?: (RetryEntry & { kind: string })[] } | undefined)?.entries ?? [];
  const retries = log.filter((entry) => entry.kind === "retrying");
  scoreAttempts(context, fixtures.requestsFor(path), { switchedAt: fixtures.failingSince ?? failedAt, retries });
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
