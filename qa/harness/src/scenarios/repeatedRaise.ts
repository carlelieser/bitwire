import { waitForMainWindow } from "../app/screens.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { openFilesWindow, SESSION } from "./steps/launcher.ts";
import { raiseField, raiseLines } from "./steps/raiseLog.ts";

const CLAUSE = 'P-67 (FEATURES §F-5.1 Settings, Window, with #251): where the desktop gives no token, starting Bitwire again "asks for attention"';
const ROUNDS = 3;
const APP15: Record<"each", CheckSpec> = {
  each: { id: "1.1", docRefs: [CLAUSE], expected: `with Files in front, Bitwire is started again from a shell ${ROUNDS} times, 8 s apart: each start writes a window.raise line with token=false and outcome=ok; whether GNOME shows its notice each time is read from the picture taken 1.5 s after each start`, severityIfFail: "S3" },
};

/** Starts Bitwire again with no token, several times, and pictures the screen after each. */
async function runApp15(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  await openFilesWindow(context);
  await waitFor("the main window loses the keyboard focus", 20_000, async () => ((await app.browser.execute(() => document.hasFocus())) ? undefined : true));
  const seen: string[] = [];
  const shots: string[] = [];
  for (let round = 1; round <= ROUNDS; round += 1) {
    const before = (await raiseLines(context)).length;
    await context.guest.exec(`${SESSION} timeout 20 /home/qa/app/bitwire-desktop >/dev/null 2>&1 || true`);
    await new Promise((resolve) => setTimeout(resolve, 1_500));
    shots.push(...(await context.evidence.step(`round-${round}`)));
    const hasFocus = await app.browser.execute(() => document.hasFocus());
    seen.push(`${(await raiseLines(context)).slice(before).join(" / ") || "(no line)"} | main has focus after: ${hasFocus}`);
    await new Promise((resolve) => setTimeout(resolve, 6_500));
  }
  const isMet = seen.every((line) => raiseField(line, "token") === "false" && raiseField(line.split(" | ")[0] ?? "", "outcome") === "ok");
  context.record.verify(APP15.each, { isMet, observed: seen.map((line, index) => `start ${index + 1}: ${line}`).join("\n"), evidence: shots });
  return isMet;
}

export const REPEATED_RAISE_SCENARIOS: Scenario[] = [
  { id: "QA-APP-15", title: "Repeated starts with no token each ask for attention", checks: Object.values(APP15), run: runApp15 },
];
