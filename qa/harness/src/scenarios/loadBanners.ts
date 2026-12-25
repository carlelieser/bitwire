import { waitForMainWindow } from "../app/screens.ts";
import type { AppSession } from "../app/session.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { rowFor, waitForState } from "./steps/jobs.ts";

const GOES = 'FEATURES §F-5.1 Sidebar (#408): "Every banner about a failed load in the main window goes in the same way when a read of what it names answers. … Each of those loads, after a failed read, is read again after 1 s, then 2 s, doubling up to 30 s, and when the engine connection returns, until it answers."';
const BANNER = "couldn't load your";

const spec = (id: string, expected: string): CheckSpec => ({ id, docRefs: [GOES], expected, severityIfFail: "S2" });
const CHECKS = {
  ended: spec("1.1", "with one completed download listed, the engine is ended; it returns by itself, and within 60 s the window is connected, lists the download, and shows no banner about a failed load, with nothing clicked"),
  held: spec("2.1", "the engine is held for 45 s and let run; within 40 s after, the window is connected, lists the download, and shows no banner about a failed load, with nothing clicked"),
};

type Seen = { banners: string; isConnected: boolean };

const see = (app: AppSession) =>
  app.browser.execute((words) => {
    const lines = document.body.innerText.split("\n").map((line) => line.trim());
    return { banners: lines.filter((line) => line.includes(words) || line.startsWith("Engine stopped") || line.includes("engine is taking longer")).join(" / "), isConnected: document.body.innerText.includes("Connected ·") };
  }, BANNER) as Promise<Seen>;

/** What the window says every `step` s, for `seconds`. */
async function watch(app: AppSession, seconds: number, step = 5): Promise<string[]> {
  const seen: string[] = [];
  for (let at = step; at <= seconds; at += step) {
    await new Promise((resolve) => setTimeout(resolve, step * 1_000));
    const now = await see(app).catch((error: Error) => ({ banners: `(the window did not answer: ${error.message.slice(0, 80)})`, isConnected: false }));
    seen.push(`${at} s: ${now.isConnected ? "connected" : "not connected"}; banners: ${now.banners || "(none)"}`);
  }
  return seen;
}

/** Waits until the window is connected, lists the download and shows no load banner; says what it shows at the end. */
async function settled(app: AppSession, boundMs: number): Promise<{ isMet: boolean; text: string }> {
  const isListed = () => rowFor(app, "tiny.bin").isExisting();
  const isMet = await waitFor("connected, listed, no load banner", boundMs, async () => {
    const now = await see(app);
    return now.isConnected && !now.banners.includes(BANNER) && (await isListed()) ? true : undefined;
  }).catch(() => false);
  const now = await see(app);
  return { isMet: isMet === true, text: `${now.isConnected ? "connected" : "not connected"}; banners: ${now.banners || "(none)"}; tiny.bin listed: ${(await isListed()) ? "yes" : "no"}` };
}

/** Every engine process as "pid state started"; a process that has ended and was not collected by its parent reads "ended, not collected". */
const engines = async (context: ScenarioContext) =>
  (await context.guest.exec("ps -C bitwired -o pid=,stat=,lstart= || true"))
    .split("\n")
    .map((line) => line.trim().replace(/ +/g, " "))
    .filter(Boolean)
    .map((line) => ({ pid: line.split(" ")[0] ?? "", isRunning: !(line.split(" ")[1] ?? "").startsWith("Z"), line: line.replace(/^(\d+) Z\S* /, "$1 (ended, not collected) ").replace(/^(\d+) [A-Y]\S* /, "$1 running since ") }));
const describeEngines = (found: Awaited<ReturnType<typeof engines>>) => found.map((engine) => engine.line).join(" | ") || "(none)";
const runningPids = (found: Awaited<ReturnType<typeof engines>>) => found.filter((engine) => engine.isRunning).map((engine) => engine.pid);

async function stepEnded(context: ScenarioContext, app: AppSession): Promise<boolean> {
  const before = await engines(context);
  await context.guest.exec("pkill -x bitwired || true");
  const seen = await watch(app, 12, 1);
  const away = await context.evidence.step("step1-engine-ended", app);
  const end = await settled(app, 45_000);
  const after = await engines(context);
  const isMet = end.isMet && runningPids(after).length === 1 && !runningPids(before).includes(runningPids(after)[0] ?? "");
  context.record.verify(CHECKS.ended, { isMet, observed: `engine ${describeEngines(before)}, ended with pkill; the window after:\n${seen.join("\n")}\nat the end (engine processes: ${describeEngines(after)}): ${end.text}`, evidence: [...away, ...(await context.evidence.step("step1-engine-back", app))] });
  return isMet;
}

async function stepHeld(context: ScenarioContext, app: AppSession): Promise<boolean> {
  const found = await engines(context);
  const pid = runningPids(found)[0] ?? "";
  if (!/^[1-9]\d*$/.test(pid)) throw new Error(`no running engine to hold; engine processes: ${describeEngines(found)}`);
  await context.guest.exec(`kill -STOP ${pid}`);
  const held = await watch(app, 45).finally(() => context.guest.exec(`kill -CONT ${pid} || true`));
  const shots = await context.evidence.step("step2-after-the-hold", app);
  const end = await settled(app, 40_000);
  const hadBanner = held.some((line) => line.includes(BANNER));
  context.record.verify(CHECKS.held, { isMet: end.isMet, observed: `engine pid ${pid} held with kill -STOP for 45 s:\n${held.join("\n")}\na banner about a failed load showed while it was held: ${hadBanner ? "yes" : "no"}\nafter kill -CONT: ${end.text}`, evidence: [...shots, ...(await context.evidence.step("step2-engine-runs", app))] });
  return end.isMet;
}

async function runLsu03(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  await addThroughDialog(context, [fixtureUrl("FX-TINY")], "setup");
  await waitForState(context, "tiny.bin", "complete", 60_000);
  const isEndedMet = await stepEnded(context, app);
  return (await stepHeld(context, app)) && isEndedMet;
}

export const LOAD_BANNER_SCENARIOS: Scenario[] = [
  { id: "QA-LSU-03", title: "Failed-load banners go by themselves when the engine answers again", checks: Object.values(CHECKS), run: runLsu03 },
];
