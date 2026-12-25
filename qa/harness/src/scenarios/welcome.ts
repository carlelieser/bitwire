import { waitForMainWindow } from "../app/screens.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { engineOf } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({
  id,
  docRefs,
  expected,
  severityIfFail,
});
const FLOW = "FEATURES §F-5.1 Welcome flow";

const WEL = {
  shown: spec("1.1", [`${FLOW}: "Shown on first launch, before the main window's content. Every step has a default and a **Skip**; **Skip setup** on any step applies the defaults for the remaining steps."`], "step 1 shows the product name, a one-line description, Get started, and Skip setup", "S2"),
  size: spec("1.2", ['FEATURES §F-5.1: "First window is 1200 × 780 pt, centered on the primary display; minimum 880 × 560 pt."'], "the window is 1200 × 780 pt, centered; minimum 880 × 560 pt", "S3"),
  landed: spec("2.1", [`${FLOW}: "Finishing lands on the **All** view with its first-run empty state."`, 'FEATURES §F-5.1 Empty states: All (no jobs ever) "No downloads yet"'], "the All view with \"No downloads yet\" and Add download", "S3"),
  defaults: spec("2.2", [`${FLOW}, Accept: "choosing **Skip setup** on step 1 leaves every setting at the defaults above"`, 'FEATURES §F-7.3: "Bitwire collects no usage statistics and shows no switch for them while it has nowhere to send them."', 'FEATURES §F-7.3: "**Crash reports** are an opt-in, off by default (`telemetry.crash_reports`)."'], "download folder the OS Downloads folder, sorting off, launch at login off, crash reports off", "S2"),
  once: spec("3.1", [`${FLOW}, Accept: "the flow does not appear on the second launch."`], "no welcome flow on the second launch", "S3"),
};

/** P-68: F-5.1's Welcome flow status clause, carried by #244 and removed by the PR that builds the flow's UI. */
const NOT_BUILT = 'P-68, FEATURES §F-5.1 Welcome flow: "This is not built yet: until it is, every launch, the first included, opens on the main window, and Settings → General has no way to run the flow."';

/** The 1440 × 900 guest maximizes a 1200 × 780 window (mutter fills most of the work area), so the size can't be seen here. */
const SIZE_BLOCKED = "environment: the 1440 × 900 guest display makes GNOME maximize a window of the documented size, so the first window's size cannot be observed in this VM";

async function readDefaults(context: ScenarioContext) {
  const settings = await engineOf(context).settings();
  const autostart = (await context.guest.exec("ls ~/.config/autostart 2>/dev/null | grep -i bitwire || echo none")).trim();
  const values = {
    "storage.default_dir": settings["storage.default_dir"],
    "storage.sort_by_category": settings["storage.sort_by_category"],
    "telemetry.crash_reports": settings["telemetry.crash_reports"],
    autostart,
  };
  const isDefault = [
    [undefined, null, "", context.config.guest.downloadsDir].includes(values["storage.default_dir"] as string),
    values["storage.sort_by_category"] === false,
    values["telemetry.crash_reports"] === false,
    autostart === "none",
  ].every(Boolean);
  return { values, isDefault };
}

async function runWel01(context: ScenarioContext): Promise<boolean> {
  const { record } = context;
  const app = await context.launchedApp();
  const welcome = await waitFor("welcome step 1 with Skip setup", 10_000, async () => ((await app.text()).includes("Skip setup") ? true : undefined)).catch(() => false);
  const firstShots = await context.evidence.step("step1-first-launch", app);
  const firstText = await app.text();
  const isBuilt = welcome === true;
  if (isBuilt) record.verify(WEL.shown, { isMet: true, observed: firstText, evidence: firstShots });
  else record.notBuilt({ ...WEL.shown, docRefs: [...WEL.shown.docRefs, NOT_BUILT] }, { observed: `no welcome flow; the first launch shows:\n${firstText}`, evidence: firstShots });
  const rect = await app.browser.getWindowRect();
  await context.evidence.note("step1-window-rect.json", JSON.stringify(rect));
  record.blockRemaining([WEL.size], `${SIZE_BLOCKED}; WebDriver window rect ${JSON.stringify(rect)}`);
  await waitForMainWindow(app, 30_000);
  const isAllView = await app.browser.execute(() => document.querySelector('[data-view-key="all"]')?.getAttribute("aria-current") === "page");
  const main = await app.text();
  const isEmptyState = isAllView && main.includes("No downloads yet") && main.includes("Add download");
  record.verify(WEL.landed, { isMet: isEmptyState, observed: `All view current: ${isAllView}\n${main}`, evidence: firstShots });
  const defaults = await readDefaults(context);
  const shown = Object.entries(defaults.values).map(([key, value]) => `${key}: ${value === undefined ? "(absent from settings.get)" : JSON.stringify(value)}`);
  record.verify(WEL.defaults, { isMet: defaults.isDefault, observed: shown.join("\n"), evidence: [] });
  await context.closeApp();
  const again = await context.launchedApp();
  await waitForMainWindow(again, 30_000);
  const secondText = await again.text();
  const secondShots = await context.evidence.step("step3-second-launch", again);
  const isOnce = !secondText.includes("Skip setup");
  if (isBuilt) record.verify(WEL.once, { isMet: isOnce, observed: secondText, evidence: secondShots });
  else record.notBuilt({ ...WEL.once, docRefs: [...WEL.once.docRefs, NOT_BUILT] }, { observed: `no welcome flow on the first launch; the second shows:\n${secondText}`, evidence: secondShots });
  // P-68: while the flow is not built, the goal is the main window with the documented defaults.
  return (isBuilt || isEmptyState) && defaults.isDefault;
}

export const WELCOME_SCENARIOS: Scenario[] = [
  { id: "QA-WEL-01", title: "First launch with Skip setup", checks: Object.values(WEL), isAboutWelcome: true, run: runWel01 },
];
