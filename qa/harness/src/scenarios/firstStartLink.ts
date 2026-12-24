import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import { fixtureUrl } from "./steps/files.ts";
import { SESSION } from "./steps/launcher.ts";

const OPENED = 'FEATURES §F-1.3 and `apps/desktop/src/opened.rs` (Lead B, 2026-12-24): what the system hands the app to open (a link, a file, a links list) becomes text for the add dialog.';
const APP13: Record<"first", CheckSpec> = {
  first: { id: "1.1", docRefs: [OPENED], expected: "started for the first time with FX-SMALL's link as its argument, Bitwire shows the add dialog holding that link within 30 s (read from the framebuffer picture: the app is not under WebDriver here) and the fixture server sees the link probed", severityIfFail: "S2" },
};

/** Starts the app itself from a shell over SSH with the link, as a system "open with" would, and looks at the screen. */
async function runApp13(context: ScenarioContext): Promise<boolean> {
  await context.guest.exec(`${SESSION} nohup /home/qa/app/bitwire-desktop ${fixtureUrl("FX-SMALL")} > /tmp/qa-app.stderr 2>&1 &`);
  const path = fixtureById("FX-SMALL").path;
  const isProbed = await waitFor("the fixture server sees the link", 30_000, async () => (context.fixtures.requestsFor(path).length > 0 ? true : undefined)).catch(() => false);
  await new Promise((resolve) => setTimeout(resolve, 3_000));
  const shots = await context.evidence.step("step1-first-start");
  const processes = (await context.guest.exec("pgrep -x -l 'bitwire-desktop|bitwired' || true")).trim().replaceAll("\n", ", ");
  const observed = `processes: ${processes || "none"}\nrequests the fixture server saw for the link within 30 s: ${context.fixtures.requestsFor(path).length}\nthe add dialog is judged from ${shots[0]}`;
  context.record.verify(APP13.first, { isMet: isProbed, observed, evidence: shots });
  return isProbed;
}

export const FIRST_START_LINK_SCENARIOS: Scenario[] = [
  { id: "QA-APP-13", title: "A first start with a link opens the add dialog", checks: Object.values(APP13), run: runApp13 },
];
