import { focusWindow, waitForMainWindow } from "../app/screens.ts";
import { settingsHandles, sectionList } from "../app/settings.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog, machineOf, waitForGone } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { engineOf, waitForProgress, waitForState } from "./steps/jobs.ts";
import { openPalette, queryPalette, type PaletteView } from "./steps/palette.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const TABLE = "FEATURES §F-5.1 Command palette";
const KEYBOARD = `${TABLE}, Keyboard: "\`↑/↓\` move, \`Enter\` runs and closes, \`Esc\` closes"`;
const MATCHING = `${TABLE}, Matching: "Commands (Selection, Go to, Commands, Plugin actions): fuzzy over labels and aliases ("speed" finds "Set speed limit")"`;
const EMPTY = `${TABLE}: "An empty query lists the 5 most recent commands, then **Commands**."`;
const TYPED = `${TABLE}, input table: "\`limit 5\`, \`limit 500k\` | "Set speed limit to 5 MB/s""; "\`limit off\` | "Remove speed limit""`;
const GO_TO = `${TABLE}: "A **Go to** row reads "Go to {view}""; ""Go to Settings: {section}" opens the settings window on that section."`;
const LISTED = `${TABLE}: "**Pause all** is listed while any job is running or waiting, **Resume all** while any is paused, and neither while the engine is away. The current theme and density are not offered again."`;

const PAL2 = {
  theme: spec("1.1", [KEYBOARD], "typing dark puts Theme: Dark first; Enter closes the palette and the window takes the dark theme", "S2"),
  recent: spec("2.1", [EMPTY, LISTED], "after Theme: Dark and then Theme: Light are run, an empty query starts with a Recent group whose first row is Theme: Dark, and Theme: Light, the theme in effect, is listed nowhere", "S3"),
  fuzzy: spec("3.1", [MATCHING], "typing speed lists the Set speed limit to … rows", "S3"),
  limit: spec("4.1", [TYPED], "typing limit 500k puts Set speed limit to 500 KB/s first, with no heading above it; after Enter the engine's download limit is 500 KB/s and the status bar says so", "S2"),
  off: spec("5.1", [TYPED], "typing limit off puts Remove speed limit first; after Enter the engine has no download limit and the status bar reads Unlimited", "S2"),
  view: spec("6.1", [GO_TO], "typing completed puts Go to Completed first; after Enter the Completed view is current", "S2"),
  settings: spec("7.1", [GO_TO], "typing settings conn puts Go to Settings: Connections first; after Enter the settings window is open on Connections", "S2"),
  pause: spec("8.1", [LISTED], "while a download runs, typing pause all puts Pause all first and Enter pauses it; reopened, Resume all is listed and Pause all is not", "S2"),
};

const rowsOf = (view: PaletteView) => `headings: ${view.headings.join(" | ") || "(none)"}\nrows: ${view.rows.join(" | ")}\nfirst element of the list is a heading: ${view.isHeadingFirst}`;

type Window = { theme: string; limit: string; view: string };

/** Runs in the main window: the theme attribute, the status bar's limit text, and the current sidebar item. */
function readWindow(): Window {
  const limit = [...document.querySelectorAll("button, [role='button']")].map((button) => button.textContent?.trim() ?? "").find((text) => text.startsWith("Speed limit:"));
  return {
    theme: document.documentElement.dataset.theme ?? "(none set)",
    limit: limit ?? "(no Speed limit text)",
    view: document.querySelector('.sidebar-item[aria-current="page"] .sidebar-label')?.textContent?.trim() ?? "(none current)",
  };
}

/** The engine's settings whose name mentions a limit, as text. */
async function engineLimits(context: ScenarioContext): Promise<string> {
  const flat = JSON.stringify(await engineOf(context).settings());
  return (flat.match(/"[^"]*limit[^"]*":(?:\{[^}]*\}|[^,}]*)/gi) ?? ["(no limit setting)"]).join(", ");
}

/** Types a query, presses Enter, waits for the palette to go, and returns what the list showed before Enter. */
async function run(context: ScenarioContext, query: string): Promise<PaletteView> {
  const app = await context.launchedApp();
  const view = await queryPalette(context, query);
  await press(context.hypervisor, ["ret"]);
  await waitForGone(app.browser, ".palette", 3_000);
  return view;
}

async function themeAndRecent(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const typed = await run(context, "dark");
  const seen = await waitFor("the window's theme to be dark", 3_000, async () => (await app.browser.execute(readWindow).then((window) => (window.theme === "dark" ? window : undefined)))).catch(() => app.browser.execute(readWindow));
  context.record.verify(PAL2.theme, { isMet: typed.rows[0] === "Theme: Dark" && seen.theme === "dark", observed: `${rowsOf(typed)}\nafter Enter: the root's theme is ${seen.theme}`, evidence: await context.evidence.step("step1-dark", app) });
  await run(context, "theme light");
  const empty = await openPalette(context);
  const recent = empty.groups.find((group) => group.heading === "Recent")?.rows ?? [];
  const isMet = empty.headings[0] === "Recent" && recent[0] === "Theme: Dark" && !empty.rows.includes("Theme: Light");
  context.record.verify(PAL2.recent, { isMet, observed: `after Theme: Dark and then Theme: Light were run:\n${rowsOf(empty)}\nRecent: ${recent.join(" | ") || "(none)"}`, evidence: await context.evidence.step("step2-recent", app) });
  await press(context.hypervisor, ["esc"]);
  await waitForGone(app.browser, ".palette", 3_000);
}

async function speedLimits(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const fuzzy = await queryPalette(context, "speed");
  const found = fuzzy.rows.filter((row) => row.startsWith("Set speed limit to "));
  context.record.verify(PAL2.fuzzy, { isMet: found.length >= 3, observed: rowsOf(fuzzy), evidence: await context.evidence.step("step3-speed", app) });
  await press(context.hypervisor, ["esc"]);
  await waitForGone(app.browser, ".palette", 3_000);
  const typed = await run(context, "limit 500k");
  const set = await waitFor("the status bar to show 500 KB/s", 3_000, async () => (await app.browser.execute(readWindow).then((window) => (window.limit.includes("500 KB/s") ? window : undefined)))).catch(() => app.browser.execute(readWindow));
  const engineSet = await engineLimits(context);
  context.record.verify(PAL2.limit, { isMet: typed.rows[0] === "Set speed limit to 500 KB/s" && !typed.isHeadingFirst && set.limit === "Speed limit: 500 KB/s" && engineSet.includes('"limits.download":"500KB"'), observed: `${rowsOf(typed)}\nafter Enter: status bar "${set.limit}"; engine: ${engineSet}`, evidence: await context.evidence.step("step4-limit", app) });
  const off = await run(context, "limit off");
  const cleared = await waitFor("the status bar to show Unlimited", 3_000, async () => (await app.browser.execute(readWindow).then((window) => (window.limit.includes("Unlimited") ? window : undefined)))).catch(() => app.browser.execute(readWindow));
  const engineOff = await engineLimits(context);
  context.record.verify(PAL2.off, { isMet: off.rows[0] === "Remove speed limit" && cleared.limit === "Speed limit: Unlimited" && !engineOff.includes('"limits.download":"'), observed: `${rowsOf(off)}\nafter Enter: status bar "${cleared.limit}"; engine: ${engineOff}`, evidence: await context.evidence.step("step5-off", app) });
}

async function goTo(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const typed = await run(context, "completed");
  const seen = await waitFor("the Completed view to be current", 3_000, async () => (await app.browser.execute(readWindow).then((window) => (window.view === "Completed" ? window : undefined)))).catch(() => app.browser.execute(readWindow));
  context.record.verify(PAL2.view, { isMet: typed.rows[0] === "Go to Completed" && seen.view === "Completed", observed: `${rowsOf(typed)}\nafter Enter: the current sidebar item is ${seen.view}`, evidence: await context.evidence.step("step6-completed", app) });
  const main = await app.browser.getWindowHandle();
  const conn = await queryPalette(context, "settings conn");
  await press(context.hypervisor, ["ret"]);
  const handle = await waitFor("the settings window", 10_000, async () => (await settingsHandles(app))[0]).catch(() => undefined);
  if (handle) await app.browser.switchToWindow(handle);
  const current = handle ? (await waitFor("a current settings section", 5_000, async () => (await sectionList(app)).find((section) => section.isCurrent)?.label).catch(() => "(none current)")) : "(no settings window within 10 s)";
  context.record.verify(PAL2.settings, { isMet: conn.rows[0] === "Go to Settings: Connections" && current === "Connections", observed: `${rowsOf(conn)}\nafter Enter: the settings window's current section is ${current}`, evidence: await context.evidence.step("step7-settings", app) });
  if (handle) await app.browser.closeWindow();
  await app.browser.switchToWindow(main);
}

async function pauseAll(context: ScenarioContext): Promise<void> {
  const machine = await machineOf(context);
  await focusWindow(machine, 10_000);
  await addThroughDialog(context, [fixtureUrl("FX-LARGE")], "large");
  await waitForProgress(context, "large.bin", 0.02, 30_000);
  const typed = await run(context, "pause all");
  const paused = await waitForState(context, "large.bin", "paused", 5_000).then((job) => job.state, (error: Error) => `not paused: ${error.message}`);
  const again = await queryPalette(context, "all");
  const isMet = typed.rows[0] === "Pause all" && paused === "paused" && again.rows.includes("Resume all") && !again.rows.includes("Pause all");
  context.record.verify(PAL2.pause, { isMet, observed: `while downloading, "pause all": ${typed.rows.join(" | ")}\nafter Enter the engine has large.bin as: ${paused}\nreopened, "all": ${again.rows.join(" | ")}`, evidence: await context.evidence.step("step8-pause", machine.app) });
  await press(context.hypervisor, ["esc"]);
}

async function runPal02(context: ScenarioContext): Promise<boolean> {
  const machine = await machineOf(context);
  await waitForMainWindow(machine.app, 30_000);
  await focusWindow(machine, 10_000);
  await themeAndRecent(context);
  await speedLimits(context);
  await goTo(context);
  await pauseAll(context);
  return true;
}

export const PALETTE_COMMAND_SCENARIOS: Scenario[] = [
  { id: "QA-PAL-02", title: "Run commands from the palette", checks: Object.values(PAL2), run: runPal02 },
];
