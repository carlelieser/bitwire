import { waitForMainWindow } from "../app/screens.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { waitForState } from "./steps/jobs.ts";
import { openFilesWindow } from "./steps/launcher.ts";
import { raiseField, raiseLines } from "./steps/raiseLog.ts";

const CLAUSE = 'P-67 (FEATURES §F-5.1 Settings, Window, with #251): brings an open window to the front "starting Bitwire again (from the app launcher or a terminal), from the tray, or by clicking a Bitwire notification", or asks for attention where the desktop gives no token';
/** The middle of GNOME's notification banner, under the top bar (1440 × 900 framebuffer). */
const BANNER = { x: 752, y: 92 };

const APP14: Record<"click", CheckSpec> = {
  click: { id: "1.1", docRefs: [CLAUSE], expected: "with Files in front, a download finishes and its notification is clicked with the real pointer: the main window takes the keyboard focus within 5 s, or GNOME shows its attention notice; a window.raise line with trigger=notification is written", severityIfFail: "S3" },
};

async function runApp14(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  // FX-LARGE takes about 50 s, which leaves time to put Files in front before it finishes.
  await addThroughDialog(context, [fixtureUrl("FX-LARGE")], "step1-add");
  await openFilesWindow(context);
  await waitFor("the main window loses the keyboard focus", 20_000, async () => ((await app.browser.execute(() => document.hasFocus())) ? undefined : true));
  await waitForState(context, "large.bin", "complete", 120_000);
  await new Promise((resolve) => setTimeout(resolve, 1_000));
  const shots = await context.evidence.step("step1-banner");
  const before = (await raiseLines(context)).length;
  await context.hypervisor.click(BANNER);
  // GNOME's attention notice lasts a few seconds, so the screen is pictured twice before the 5 s bound.
  for (const delayMs of [1_000, 1_500]) {
    await new Promise((resolve) => setTimeout(resolve, delayMs));
    shots.push(...(await context.evidence.step(`step1-after-${delayMs}`)));
  }
  const hasFocus = await waitFor("the main window has the keyboard focus", 5_000, async () => ((await app.browser.execute(() => document.hasFocus())) ? true : undefined)).catch(() => false);
  shots.push(...(await context.evidence.step("step1-after-click", app)));
  const line = (await raiseLines(context)).slice(before).at(-1) ?? "";
  const observed = `the banner was clicked with the real pointer at ${BANNER.x},${BANNER.y} (see step1-banner for what was there)\nmain window took the keyboard focus within 5 s: ${hasFocus}\nGNOME's attention notice is judged from the pictures taken 1 s and 2.5 s after the click\nraise line: ${line || "(none written)"}`;
  const isMet = raiseField(line, "trigger") === "notification" && (hasFocus || raiseField(line, "outcome") === "ok");
  context.record.verify(APP14.click, { isMet, observed, evidence: shots });
  return isMet;
}

export const NOTIFICATION_CLICK_SCENARIOS: Scenario[] = [
  { id: "QA-APP-14", title: "Clicking a notification brings Bitwire forward", checks: Object.values(APP14), run: runApp14 },
];
