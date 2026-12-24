import { waitForMainWindow } from "../app/screens.ts";
import { activateTrayItem, rightClickTrayIcon, trayMenuItems } from "../app/tray.ts";
import { press } from "../app/ui.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { downloadedFile, expectedDigest, fixtureUrl, listDownloads } from "./steps/files.ts";
import { rowFor, waitForProgress, waitForState } from "./steps/jobs.ts";
import { resumeEvidence } from "./steps/resume.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({
  id,
  docRefs,
  expected,
  severityIfFail,
});

const RESUMES = 'FEATURES §F-2.2: "Resumes across pause, app restart, crash, sleep/wake, network change."';
const LARGE = fixtureById("FX-LARGE");
const NAME = "large.bin";

/** Adds FX-LARGE and waits until more than the fraction has arrived. */
async function startLarge(context: ScenarioContext, fraction: number, boundMs: number) {
  await addThroughDialog(context, [fixtureUrl("FX-LARGE")], "step1");
  await waitForProgress(context, NAME, fraction, boundMs);
}

async function verifyDigest(context: ScenarioContext, check: CheckSpec, label: string): Promise<boolean> {
  const file = await downloadedFile(context, NAME);
  const shots = await context.evidence.step(label, await context.launchedApp());
  return context.record.verify(check, { isMet: file.sha256 === expectedDigest(LARGE), observed: file.describe(), evidence: shots });
}

const CTL = {
  paused: spec("2.1", ['FEATURES §F-3.2: "Pause / resume | Any non-terminal job; resume re-queues it"', 'FEATURES §F-5.1: "`Space` pause/resume"'], "listed under Paused; open responses ended; no request until resume", "S2"),
  resumed: spec("3.1", [RESUMES], "every request after the resume starts past byte 0; bytes fetched again ≤ 16 MB per connection", "S2"),
  digest: spec("3.2", [], "the file's SHA-256 is the fixture's", "S1"),
};

async function runCtl01(context: ScenarioContext): Promise<boolean> {
  const { fixtures, hypervisor } = context;
  const app = await context.launchedApp();
  await startLarge(context, 0.1, 20_000);
  await rowFor(app, NAME).click();
  await press(hypervisor, ["spc"]);
  await waitForState(context, NAME, "paused", 2_000);
  const pausedAt = Date.now();
  const isDrained = await waitFor("open responses end", 5_000, async () => (fixtures.openRequestsFor(LARGE.path) === 0 ? true : undefined)).catch(() => false);
  const shots = await context.evidence.step("step2-paused", app);
  const resumedAt = Date.now();
  const duringPause = fixtures.requestsFor(LARGE.path).filter((r) => r.startedAt > pausedAt && r.startedAt < resumedAt);
  const isPaused = isDrained && duringPause.length === 0;
  context.record.verify(CTL.paused, { isMet: isPaused, observed: `open responses ended: ${isDrained}; requests while paused: ${duringPause.length}`, evidence: shots });
  await press(hypervisor, ["spc"]);
  await waitForState(context, NAME, "complete", 120_000);
  const resume = resumeEvidence(fixtures.requestsFor(LARGE.path), { since: resumedAt, size: LARGE.size });
  context.record.verify(CTL.resumed, { isMet: resume.isResumed, observed: resume.describe(), evidence: [] });
  return (await verifyDigest(context, CTL.digest, "step3-completed")) && resume.isResumed;
}

const RES1 = {
  quit: spec("2.1", ['FEATURES §F-5.1 Tray, Lifecycle: "**Stop downloads and quit** | `engine.pauseAll`, engine stop, UI exit; listed only while jobs are active"'], "the tray menu lists Stop downloads and quit; after it, no app or engine process; the part file kept and nothing at the final path", "S2"),
  restarted: spec("3.1", [RESUMES, 'FEATURES §F-5.1 Engine connection: "Downloads resume from their last checkpoint."'], "after starting the app the job is listed Paused; Space resumes it; requests start past byte 0; bytes fetched again ≤ 16 MB per connection", "S1"),
  digest: spec("3.2", [], "the file's SHA-256 is the fixture's", "S1"),
};

async function quitFromTray(context: ScenarioContext): Promise<{ menu: string; shots: string[] }> {
  await rightClickTrayIcon(context.hypervisor);
  const shots = await context.evidence.step("step2-tray-right-click");
  const items = await trayMenuItems(context.guest);
  await press(context.hypervisor, ["esc"]);
  await activateTrayItem(context.guest, "Stop downloads and quit");
  await waitFor("no app or engine process", 15_000, async () =>
    (await context.guest.exec("pgrep -x 'bitwire-desktop|bitwired' || echo none")).trim() === "none" ? true : undefined,
  );
  return { menu: items.map((item) => `${item.label}${item.isEnabled ? "" : " (off)"}`).join(" | "), shots };
}

async function runRes01(context: ScenarioContext): Promise<boolean> {
  const { fixtures, record } = context;
  await startLarge(context, 0.2, 30_000);
  const quit = await quitFromTray(context);
  await context.closeApp();
  const final = await downloadedFile(context, NAME);
  const parts = (await listDownloads(context)).filter((entry) => entry !== NAME);
  const isQuit = quit.menu.includes("Stop downloads and quit") && !final.sha256 && parts.length > 0;
  record.verify(RES1.quit, { isMet: isQuit, observed: `tray menu: ${quit.menu}\nfinal path: ${final.describe()}; other entries: ${parts.join(", ")}`, evidence: quit.shots });
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  const paused = await waitForState(context, NAME, "paused", 10_000);
  const restartedAt = Date.now();
  await rowFor(app, NAME).click();
  await press(context.hypervisor, ["spc"]);
  await waitForState(context, NAME, "complete", 180_000);
  const resume = resumeEvidence(fixtures.requestsFor(LARGE.path), { since: restartedAt, size: LARGE.size });
  const shots = await context.evidence.step("step3-completed", app);
  record.verify(RES1.restarted, { isMet: resume.isResumed, observed: `listed as ${paused.state} after the restart\n${resume.describe()}`, evidence: shots });
  return (await verifyDigest(context, RES1.digest, "step3-file")) && resume.isResumed;
}

const RES2 = {
  banner: spec("2.1", ['FEATURES §F-5.1 Engine connection: Banner "Engine stopped. Reconnecting…" with **Restart engine**; job list dimmed; job actions disabled', "same section, Accept: banner within 1 s"], "banner text exact with Restart engine within 1 s; list dimmed; job actions disabled", "S2"),
  recovered: spec("3.1", ['FEATURES §F-5.1 Engine connection, Accept: "the download resumes after reconnecting with no user action."'], "the banner clears and the job completes with no input; bytes fetched again ≤ 16 MB per connection", "S1"),
  digest: spec("3.2", [], "the file's SHA-256 is the fixture's", "S1"),
};

/** Reads the engine-stopped banner and the list's state, as the person sees them. */
function readOutage(browser: WebdriverIO.Browser) {
  return browser.execute(() => {
    const banner = [...document.querySelectorAll('[role="alert"], [role="status"], .bw-banner, .banner')]
      .map((element) => (element as HTMLElement).innerText.trim())
      .find((text) => text.includes("Engine stopped"));
    if (!banner) return null;
    const grid = document.querySelector(".job-grid") as HTMLElement | null;
    const opacity = grid ? Number(getComputedStyle(grid).opacity) : 1;
    const row = document.querySelector(".job-row") as HTMLElement | null;
    const rowLook = row ? { opacity: getComputedStyle(row).opacity, color: getComputedStyle(row).color } : null;
    const isDimmed = Boolean(grid?.hasAttribute("data-dimmed")) || opacity < 1;
    const actions = [...document.querySelectorAll(".job-row button")] as HTMLButtonElement[];
    const areActionsOff = actions.length > 0 && actions.every((button) => button.disabled || button.getAttribute("aria-disabled") === "true");
    return { banner, isDimmed, areActionsOff, opacity, rowLook, dataDimmed: grid?.hasAttribute("data-dimmed") ?? false };
  });
}

async function runRes02(context: ScenarioContext): Promise<boolean> {
  const { fixtures, record, guest } = context;
  const app = await context.launchedApp();
  await startLarge(context, 0.2, 30_000);
  const pid = (await guest.exec("pgrep -x bitwired")).trim();
  const killedAt = Date.now();
  await guest.exec(`kill -KILL ${pid}`);
  const outage = await waitFor("engine-stopped banner", 1_000, () => readOutage(app.browser)).catch(() => undefined);
  const shots = await context.evidence.step("step2-banner", app);
  const isBannerRight = Boolean(outage?.banner.includes("Engine stopped. Reconnecting…") && outage.banner.includes("Restart engine"));
  const isOutageShown = isBannerRight && Boolean(outage?.isDimmed && outage.areActionsOff);
  record.verify(RES2.banner, { isMet: isOutageShown, observed: outage ? JSON.stringify(outage) : "no banner within 1 s", evidence: shots });
  await waitForState(context, NAME, "complete", 180_000);
  const isCleared = (await app.text()).includes("Engine stopped") === false;
  const resume = resumeEvidence(fixtures.requestsFor(LARGE.path), { since: killedAt, size: LARGE.size });
  const doneShots = await context.evidence.step("step3-completed", app);
  record.verify(RES2.recovered, { isMet: isCleared && resume.isResumed, observed: `banner cleared: ${isCleared}\n${resume.describe()}`, evidence: doneShots });
  return (await verifyDigest(context, RES2.digest, "step3-file")) && isCleared;
}

export const CONTROL_SCENARIOS: Scenario[] = [
  { id: "QA-CTL-01", title: "Pause and resume a download", checks: Object.values(CTL), run: runCtl01 },
  { id: "QA-RES-01", title: "Quit the app mid-download and start it again", checks: Object.values(RES1), run: runRes01 },
  { id: "QA-RES-02", title: "The engine dies mid-download", checks: Object.values(RES2), run: runRes02 },
];
