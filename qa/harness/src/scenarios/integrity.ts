import { withText } from "../app/ui.ts";
import { createHash } from "node:crypto";
import { addDialogText, clickDownload } from "../app/screens.ts";
import { typeText } from "../app/ui.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import type { JobView } from "../guest/engine.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { openAndType, showColumn } from "./steps/dialogs.ts";
import { bodyRequests, describeRequests, downloadedFile, expectedDigest, fixtureUrl, listDownloads, partFiles, rangeStart, writeGuestFile } from "./steps/files.ts";
import { engineOf, UI_BOUND_MS, waitForCell, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({
  id,
  docRefs,
  expected,
  severityIfFail,
});
const F41 = "FEATURES §F-4.1";
const FINAL_ONLY = 'FEATURES §F-4.2: "Files appear at their final name only when complete and verified."';
const SMALL = fixtureById("FX-SMALL");

/** Types into the add dialog's checksum field on the real keyboard. */
async function typeChecksum(context: ScenarioContext, value: string): Promise<void> {
  const app = await context.launchedApp();
  await app.browser.$(".checksum-input").click();
  await typeText(context.hypervisor, value);
}

/** Waits for a job in the state that is not one of the known ids. */
function waitForOtherJob(context: ScenarioContext, known: string[], state: string, boundMs: number): Promise<JobView> {
  return waitFor(`a new job in state ${state}`, boundMs, async () =>
    (await engineOf(context).jobs()).find((job) => !known.includes(job.id) && job.state === state),
  );
}

const INT1 = {
  recognized: spec("1.1", [`FEATURES §F-5.1 Add dialog, messages, Checksum recognized: "Algorithm name, e.g. \\"SHA-256\\""`], "the field's message reads \"SHA-256\"", "S3"),
  verified: spec("2.1", [`${F41}: "Status shown in list: unverified / verified / mismatch, in the job list's Checksum column"`, "P-22: \"Verified\""], "Checksum column reads exactly \"Verified\"", "S2"),
  mismatch: spec("3.1", [`${F41}: Checksum column "Mismatch"`], "Checksum column reads \"Mismatch\"; the failure names a checksum mismatch", "S2"),
  noFile: spec("3.2", [FINAL_ONLY], "no file at the failed job's final name; small.bin unchanged", "S1"),
};

async function runInt01(context: ScenarioContext): Promise<boolean> {
  const { record } = context;
  const digest = expectedDigest(SMALL);
  await openAndType(context, [fixtureUrl("FX-SMALL")]);
  const app = await context.launchedApp();
  await typeChecksum(context, `sha256:${digest}`);
  const message = await waitFor("checksum field message", 2_000, async () => ((await addDialogText(app)).includes("SHA-256") ? "SHA-256" : undefined)).catch(() => "(no SHA-256 message)");
  const shots = await context.evidence.step("step1-checksum", app);
  record.verify(INT1.recognized, { isMet: message === "SHA-256", observed: await addDialogText(app), evidence: shots });
  await clickDownload(app, 5_000);
  const first = await waitForState(context, "small.bin", "complete", 30_000);
  await showColumn(context, "Checksum");
  const verified = (await waitForCell(app, { name: "small.bin", column: "Checksum" }, { pattern: /^Verified$/, boundMs: UI_BOUND_MS })).text;
  const verifiedShots = await context.evidence.step("step2-verified", app);
  record.verify(INT1.verified, { isMet: verified === "Verified", observed: `Checksum cell: ${JSON.stringify(verified)}`, evidence: verifiedShots });
  await openAndType(context, [fixtureUrl("FX-SMALL")]);
  await withText(await app.browser.$('[role="alertdialog"]'), "Add again").click();
  const wrong = `${digest.slice(0, -1)}${digest.endsWith("0") ? "1" : "0"}`;
  await typeChecksum(context, `sha256:${wrong}`);
  await clickDownload(app, 5_000);
  const failed = await waitForOtherJob(context, [first.id], "failed", 30_000);
  const mismatch = (await waitForCell(app, { name: failed.name, column: "Checksum" }, { pattern: /^Mismatch$/, boundMs: UI_BOUND_MS })).text;
  const state = (await waitForCell(app, { name: failed.name, column: "State" }, { pattern: /checksum/i, boundMs: UI_BOUND_MS })).text;
  const failedShots = await context.evidence.step("step3-mismatch", app);
  record.verify(INT1.mismatch, { isMet: mismatch === "Mismatch" && /checksum/i.test(state), observed: `Checksum: ${mismatch}; State: ${state}; job: ${JSON.stringify(failed)}`, evidence: failedShots });
  const atFinal = await downloadedFile(context, failed.name);
  const original = await downloadedFile(context, "small.bin");
  const isClean = !atFinal.sha256 && original.sha256 === digest;
  record.verify(INT1.noFile, { isMet: isClean, observed: `${atFinal.describe()}; ${original.describe()}; folder: ${(await listDownloads(context)).join(", ")}`, evidence: failedShots });
  return verified === "Verified" && isClean;
}

const INT2 = {
  restarted: spec("1.1", [`${F41}, Accept: "a server sending a wrong \`Repr-Digest\` yields a job \`Failed\` with \`checksum_mismatch\` after one automatic restart"`], "the file fetched twice from byte 0, then nothing", "S2"),
  reason: spec("1.2", [`${F41}, Accept: \`checksum_mismatch\``], "the failure is checksum_mismatch", "S2"),
  kept: spec("1.3", [`${F41}, Accept: "the part file is kept for inspection, and nothing appears at the final path"`], "part file exists; nothing at the final path", "S1"),
};

async function runInt02(context: ScenarioContext): Promise<boolean> {
  const { record, fixtures } = context;
  const fixture = fixtureById("FX-BADDIGEST");
  const app = await context.launchedApp();
  await openAndType(context, [fixtureUrl("FX-BADDIGEST")]);
  await clickDownload(app, 5_000);
  const failed = await waitForState(context, "bad.bin", "failed", 60_000);
  const failedAt = Date.now();
  const shots = await context.evidence.step("step1-failed", app);
  const records = fixtures.requestsFor(fixture.path);
  const fromZero = bodyRequests(records).filter((r) => rangeStart(r) === 0);
  const after = records.filter((r) => r.startedAt > failedAt);
  record.verify(INT2.restarted, { isMet: fromZero.length === 2 && after.length === 0, observed: `from byte 0: ${fromZero.length}; after Failed: ${after.length}\n${describeRequests(records)}`, evidence: shots });
  const job = await engineOf(context).job(failed.id);
  record.verify(INT2.reason, { isMet: JSON.stringify(job).includes("checksum_mismatch"), observed: JSON.stringify(job, null, 1), evidence: shots });
  const parts = await partFiles(context, "bad.bin");
  const atFinal = await downloadedFile(context, "bad.bin");
  const isKept = parts.length > 0 && !atFinal.sha256;
  record.verify(INT2.kept, { isMet: isKept, observed: `part files: ${parts.join(", ") || "none"}; ${atFinal.describe()}`, evidence: shots });
  return isKept;
}

const INT3 = {
  offered: spec("2.1", [`${F41} Sidecar files: "the filled field reads \\"SHA-256 from {sidecar file}\\""`], "the field reads exactly \"SHA-256 from file.iso.sha256\" (UNCLEAR if it names the sidecar's URL instead)", "S3"),
  verified: spec("3.1", [`${F41} Sidecar files`, `${F41}: Checksum column`], "Checksum column \"Verified\"; exactly one request for file.iso.sha256", "S2"),
};

async function runInt03(context: ScenarioContext): Promise<boolean> {
  const { record, fixtures } = context;
  const app = await context.launchedApp();
  await context.guest.exec("~/app/bitwire config set checksum.sidecar_discovery true");
  await openAndType(context, [fixtureUrl("FX-SIDECAR")]);
  const offer = await waitFor("Use published checksum offered", 5_000, async () => {
    const button = await withText(await app.browser.$('[role="alertdialog"]'), "Use published checksum");
    return (await button.isExisting()) ? button : undefined;
  });
  await offer.click();
  const dialog = await addDialogText(app);
  const value = await app.browser.$(".checksum-input").getValue();
  const shots = await context.evidence.step("step2-published", app);
  const exact = "SHA-256 from file.iso.sha256";
  const observed = `field: ${value}\n${dialog}`;
  if (dialog.includes(exact) || value.includes(exact)) record.verify(INT3.offered, { isMet: true, observed, evidence: shots });
  else if (dialog.includes(`${fixtureUrl("FX-SIDECAR")}.sha256`)) record.unclear(INT3.offered, { observed, evidence: shots });
  else record.verify(INT3.offered, { isMet: false, observed, evidence: shots });
  await clickDownload(app, 5_000);
  await waitForState(context, "file.iso", "complete", 30_000);
  await showColumn(context, "Checksum");
  const cell = (await waitForCell(app, { name: "file.iso", column: "Checksum" }, { pattern: /^Verified$/, boundMs: UI_BOUND_MS })).text;
  const sidecarRequests = fixtures.requestsFor(`${fixtureById("FX-SIDECAR").path}.sha256`).length;
  const doneShots = await context.evidence.step("step3-verified", app);
  const isVerified = cell === "Verified" && sidecarRequests === 1;
  record.verify(INT3.verified, { isMet: isVerified, observed: `Checksum cell: ${JSON.stringify(cell)}; sidecar requests: ${sidecarRequests}`, evidence: doneShots });
  return isVerified;
}

const FIN = {
  told: spec("1.1", ['FEATURES §F-5.1 Add dialog, messages, Name clash under Rename: "\\"Will save as {new name}\\""'], "the row reads \"Will save as large (1).bin\"", "S3"),
  late: spec("2.1", ['FEATURES §F-4.2, Accept: "no file exists at the final path at any point before verification"'], "large (1).bin never appears before the job is Completed", "S1"),
  both: spec("2.2", ['FEATURES §F-4.2: "Conflict policy when the name exists: rename (`name (1).ext`, default)"'], "large (1).bin has the fixture's SHA-256; large.bin still holds its 100 bytes", "S1"),
};
const OLD_CONTENT = "qa-fin-01 ".repeat(10);

async function runFin01(context: ScenarioContext): Promise<boolean> {
  const { record } = context;
  await writeGuestFile(context, "large.bin", OLD_CONTENT);
  const typed = await openAndType(context, [fixtureUrl("FX-LARGE")]);
  const app = await context.launchedApp();
  const told = await waitFor("the row's clash line", 5_000, async () => ((await addDialogText(app)).includes("Will save as") ? true : undefined)).catch(() => false);
  const shots = await context.evidence.step("step1-clash", app);
  const dialog = await addDialogText(app);
  record.verify(FIN.told, { isMet: told === true && dialog.includes("Will save as large (1).bin"), observed: dialog || typed.dialog, evidence: shots });
  await clickDownload(app, 5_000);
  const early: string[] = [];
  await waitFor("large (1).bin complete, watching the folder", 120_000, async () => {
    const [files, jobs] = await Promise.all([listDownloads(context), engineOf(context).jobs()]);
    const job = jobs.find((candidate) => candidate.input === fixtureUrl("FX-LARGE"));
    if (files.includes("large (1).bin") && job?.state !== "complete") early.push(`${new Date().toISOString()} ${job?.state}`);
    return job?.state === "complete" ? job : undefined;
  });
  const doneShots = await context.evidence.step("step2-completed", app);
  record.verify(FIN.late, { isMet: early.length === 0, observed: early.length ? `seen early: ${early.join("; ")}` : "never seen before Completed", evidence: doneShots });
  const copy = await downloadedFile(context, "large (1).bin");
  const old = await downloadedFile(context, "large.bin");
  const oldDigest = createHash("sha256").update(OLD_CONTENT).digest("hex");
  const isBoth = copy.sha256 === expectedDigest(fixtureById("FX-LARGE")) && old.sha256 === oldDigest;
  record.verify(FIN.both, { isMet: isBoth, observed: `${copy.describe()}; ${old.describe()} (expected ${oldDigest})`, evidence: doneShots });
  return isBoth && early.length === 0;
}

export const INTEGRITY_SCENARIOS: Scenario[] = [
  { id: "QA-INT-01", title: "A checksum the person types", checks: Object.values(INT1), run: runInt01 },
  { id: "QA-INT-02", title: "A server that sends a wrong digest", checks: Object.values(INT2), run: runInt02 },
  { id: "QA-INT-03", title: "A published checksum next to the file", checks: Object.values(INT3), run: runInt03 },
  { id: "QA-FIN-01", title: "Saving next to a file with the same name", checks: Object.values(FIN), run: runFin01 },
];
