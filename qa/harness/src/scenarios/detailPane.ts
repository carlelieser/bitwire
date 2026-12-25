// QA-DET-01: one download's detail pane while it downloads and once it completes (FEATURES §5 "Detail pane").

import { chooseTab, describeItems, isRowFocused, readOverview, readPane, readPanel, type PaneView } from "../app/detailPane.ts";
import { press } from "../app/ui.ts";
import type { AppSession } from "../app/session.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import { waitFor } from "../run/wait.ts";
import { DET, expectedRequestText, segmentLabelFor } from "./detailSpecs.ts";
import { addThroughDialog, waitForToast } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { rowFor, UI_BOUND_MS, waitForProgress, waitForState } from "./steps/jobs.ts";

const CTRL = "\uE009";
const LARGE = "large.bin";
const SMALL = "small.bin";
const TABS = ["Overview", "Connections", "Integrity", "Log", "Request"];
const STATUSES = ["Connecting", "Downloading", "Stalled", "Retrying"];
const NO_CONNECTIONS = "No open connections. Connections open while the download is active.";
const NO_CHECKSUM = "No checksum to verify against. Add one to confirm the file is intact.";

const describePane = (pane: PaneView) =>
  `shown: ${pane.isShown}; right of the list: ${pane.isRightOfList}; width ${pane.width}\nheader: ${JSON.stringify(pane.header)}\ntabs: ${pane.tabs.map((tab) => `${tab.label}${tab.isSelected ? " (selected)" : ""}`).join(", ")}`;

/** Waits until the pane's selected tab shows text that satisfies the test; returns the panel either way. */
async function panelWhen(context: ScenarioContext, test: (panel: Awaited<ReturnType<typeof readPanel>>) => boolean) {
  const app = await context.launchedApp();
  return waitFor("the tab's content", UI_BOUND_MS, async () => {
    const panel = await readPanel(app);
    return test(panel) ? panel : undefined;
  }).catch(() => readPanel(app));
}

const selectedCount = (app: AppSession): Promise<number> => app.browser.execute(() => document.querySelectorAll('.job-row[aria-selected="true"]').length);

/** Ctrl+click on a row, as one WebDriver action sequence. */
async function toggleRow(app: AppSession, name: string): Promise<void> {
  const row = await rowFor(app, name);
  const { browser } = app;
  await browser.actions([browser.action("key").down(CTRL).pause(10).pause(10).pause(10).up(CTRL), browser.action("pointer").pause(10).move({ origin: row }).down().up()]);
}

async function stepHidden(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await addThroughDialog(context, [fixtureUrl("FX-SMALL")], "step1");
  await waitForState(context, SMALL, "complete", 30_000);
  // A newly added row may come selected; Ctrl+click toggles it off (FEATURES §5 "Selection and keyboard").
  if ((await selectedCount(app)) > 0) await toggleRow(app, SMALL);
  const selected = await waitFor("no row selected", UI_BOUND_MS, async () => ((await selectedCount(app)) === 0 ? 0 : undefined)).catch(() => selectedCount(app));
  const pane = await readPane(app);
  const shots = await context.evidence.step("step1-nothing-selected", app);
  const observed = `selected rows: ${selected}\n${describePane(pane)}`;
  if (selected > 0) context.record.unclear(DET.hidden, { observed: `${observed}\na row was already selected after the add, so "nothing selected" was not reached`, evidence: shots });
  else context.record.verify(DET.hidden, { isMet: !pane.isShown, observed, evidence: shots });
}

async function stepHeader(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  // A global cap keeps large.bin downloading through every step (about 200 s); a job's own options stay unset.
  await context.guest.exec("~/app/bitwire limit 1M");
  await addThroughDialog(context, [fixtureUrl("FX-LARGE")], "step2");
  await waitForProgress(context, LARGE, 0.05, 30_000);
  await rowFor(app, LARGE).click();
  const pane = await waitFor("the pane", UI_BOUND_MS, async () => ((await readPane(app)).isShown ? readPane(app) : undefined)).catch(() => readPane(app));
  const shots = await context.evidence.step("step2-pane", app);
  const observed = describePane(pane);
  const hasButtons = pane.header.buttons.length >= 2 && pane.header.buttons.includes("More actions");
  const isHeaded = pane.isShown && pane.isRightOfList && pane.header.name === LARGE && pane.header.state !== "" && hasButtons;
  context.record.verify(DET.header, { isMet: isHeaded, observed, evidence: shots });
  context.record.verify(DET.width, { isMet: pane.width === 360, observed: `width ${pane.width} px`, evidence: shots });
  const labels = pane.tabs.map((tab) => tab.label);
  const isOverview = pane.tabs.find((tab) => tab.isSelected)?.label === "Overview";
  context.record.verify(DET.tabs, { isMet: labels.join("|") === TABS.join("|") && isOverview, observed, evidence: shots });
  if (labels.includes("Sources")) context.record.verify(DET.sources, { isMet: true, observed, evidence: shots });
  else context.record.notBuilt(DET.sources, { observed: `${observed}\nno Sources tab; TODO lists it as not built`, evidence: shots });
  return isHeaded;
}

async function stepOverview(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const view = await readOverview(app);
  const shots = await context.evidence.step("step3-overview", app);
  const [amount = "", elapsed = ""] = view.progress;
  const hasAmount = /^\S+ \S*B of \S+ \S*B · \d+%\s*\S+ \S*B\/s · .+ left$/.test(amount);
  const isProgress = hasAmount && /^Elapsed \S/.test(elapsed);
  context.record.verify(DET.progress, { isMet: isProgress, observed: view.progress.join("\n") || "(no progress lines)", evidence: shots });
  const wanted = view.segments ? segmentLabelFor(view.segments.cells) : "(no map)";
  context.record.verify(DET.segments, { isMet: view.segments?.label === wanted, observed: `label: ${view.segments?.label ?? "(no role=img map)"}\ncells drawn: ${JSON.stringify(view.segments?.cells ?? {})} → ${wanted}`, evidence: shots });
  const order = ["Folder", "URL", "Queue", "Category", "Added", "Type", "Resumable"];
  const byLabel = new Map(view.details.map((item) => [item.label, item]));
  const isOrdered = view.details.map((item) => item.label).join("|") === order.join("|");
  const hasButtons = Boolean(byLabel.get("Folder")?.buttons.includes("Reveal") && byLabel.get("URL")?.buttons.includes("Copy"));
  context.record.verify(DET.details, { isMet: isOrdered && hasButtons && byLabel.get("Resumable")?.text === "Yes", observed: describeItems(view.details), evidence: shots });
  return isProgress;
}

async function stepCopy(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await app.browser.$('//aside[@aria-label="Details"]//dt[normalize-space(.)="URL"]/following-sibling::dd[1]//button[normalize-space(.)="Copy"]').click();
  const toast = await waitForToast(app.browser, UI_BOUND_MS).catch(() => "(no toast)");
  const shots = await context.evidence.step("step4-copied", app);
  context.record.verify(DET.copied, { isMet: toast.split("\n").some((line) => line.trim() === "Copied URL"), observed: `toast: ${JSON.stringify(toast)}`, evidence: shots });
}

async function stepFocus(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await rowFor(app, LARGE).click();
  await press(context.hypervisor, ["ret"]);
  const isInside = await waitFor("focus in the pane", 2_000, async () => ((await readPane(app)).isFocusInside ? true : undefined)).catch(() => false);
  const inShots = await context.evidence.step("step5-enter", app);
  await press(context.hypervisor, ["esc"]);
  const isBack = await waitFor("focus on the row", 2_000, async () => ((await isRowFocused(app, LARGE)) ? true : undefined)).catch(() => false);
  const backShots = await context.evidence.step("step5-esc", app);
  context.record.verify(DET.focus, { isMet: isInside && isBack, observed: `after Enter, focus inside the pane: ${isInside}; after Esc, focus on ${LARGE}'s row: ${isBack}`, evidence: [...inShots, ...backShots] });
}

async function stepConnections(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await chooseTab(app, "Connections");
  const panel = await panelWhen(context, (shown) => /connections/.test(shown.text) && shown.text.includes("Downloading"));
  const shots = await context.evidence.step("step6-connections", app);
  // The tab's text: the summary line, then the table's header row, then one line per connection.
  const [summary = "", , ...rows] = panel.text.split("\n").map((line) => line.trim()).filter(Boolean);
  const statuses = rows.map((line) => STATUSES.find((status) => line.includes(status)));
  const isSummary = /^\d+ of \d+ connections( · this host allows \d+)?$/.test(summary);
  const isTable = statuses.length > 0 && statuses.every(Boolean) && statuses.includes("Downloading");
  context.record.verify(DET.connections, { isMet: isSummary && isTable, observed: panel.text, evidence: shots });
}

async function stepIntegrityAndLog(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await chooseTab(app, "Integrity");
  const integrity = await panelWhen(context, (shown) => shown.text.includes(NO_CHECKSUM));
  const integrityShots = await context.evidence.step("step7-integrity", app);
  context.record.verify(DET.integrity, { isMet: integrity.text.includes(NO_CHECKSUM) && integrity.text.includes("Add checksum…"), observed: integrity.text, evidence: integrityShots });
  await chooseTab(app, "Log");
  const isLogged = (messages: string[]) => messages.includes("Added") && messages.includes("Started") && messages.some((message) => /^Downloading .+, resumable$/.test(message));
  const log = await panelWhen(context, (shown) => isLogged(shown.log.map((line) => line.message)));
  const logShots = await context.evidence.step("step8-log", app);
  const isTimed = log.log.length > 0 && log.log.every((line) => /^\d\d:\d\d:\d\d$/.test(line.time));
  context.record.verify(DET.log, { isMet: isLogged(log.log.map((line) => line.message)) && isTimed, observed: log.log.map((line) => `${line.time}  ${line.message}`).join("\n") || log.text, evidence: logShots });
}

async function stepRequest(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await chooseTab(app, "Request");
  const panel = await panelWhen(context, (shown) => shown.rows.length > 0);
  const shots = await context.evidence.step("step9-request", app);
  const link = fixtureUrl("FX-LARGE");
  const wrong = panel.rows.filter((row) => expectedRequestText(row.label, link) !== undefined && row.text !== expectedRequestText(row.label, link));
  const labels = panel.rows.map((row) => row.label);
  const isMethodAfterLink = labels[0] === "Link" && labels[1] === "Method";
  const isWhole = ["User agent", "Referrer", "Headers", "Cookies", "Connections", "Speed limit"].every((label) => labels.includes(label));
  const hasActions = panel.text.includes("Copy request") && panel.text.includes("Edit…");
  context.record.verify(DET.request, { isMet: wrong.length === 0 && isMethodAfterLink && isWhole && hasActions, observed: `${describeItems(panel.rows)}\n---\n${panel.text}`, evidence: shots });
}

async function stepCompleted(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await rowFor(app, SMALL).click();
  const kept = await waitFor("small.bin in the pane", UI_BOUND_MS, async () => {
    const pane = await readPane(app);
    return pane.header.name === SMALL ? pane : undefined;
  }).catch(() => readPane(app));
  const keptShots = await context.evidence.step("step10-other-job", app);
  context.record.verify(DET.lastTab, { isMet: kept.tabs.find((tab) => tab.isSelected)?.label === "Request", observed: describePane(kept), evidence: keptShots });
  await chooseTab(app, "Overview");
  const overview = await readOverview(app);
  await chooseTab(app, "Connections");
  const connections = await panelWhen(context, (shown) => shown.text.includes(NO_CONNECTIONS));
  await chooseTab(app, "Log");
  const log = await panelWhen(context, (shown) => shown.log.some((line) => line.message === "Completed"));
  const shots = await context.evidence.step("step11-completed", app);
  const isTook = overview.progress.some((line) => /^Took \S.* · \S+ \S*B\/s average$/.test(line));
  const hasCompleted = overview.details.some((item) => item.label === "Completed");
  const isDone = isTook && hasCompleted && connections.text === NO_CONNECTIONS && log.log.some((line) => line.message === "Completed");
  const observed = `Overview progress:\n${overview.progress.join("\n")}\nDetails:\n${describeItems(overview.details)}\nConnections: ${connections.text}\nLog:\n${log.log.map((line) => `${line.time}  ${line.message}`).join("\n")}`;
  context.record.verify(DET.completed, { isMet: isDone, observed, evidence: shots });
  return isDone;
}

async function runDet01(context: ScenarioContext): Promise<boolean> {
  await stepHidden(context);
  const isHeaded = await stepHeader(context);
  const isProgress = await stepOverview(context);
  await stepCopy(context);
  await stepFocus(context);
  await stepConnections(context);
  await stepIntegrityAndLog(context);
  await stepRequest(context);
  const isDone = await stepCompleted(context);
  return isHeaded && isProgress && isDone;
}

export const DETAIL_SCENARIOS: Scenario[] = [{ id: "QA-DET-01", title: "One download's detail pane, while it downloads and once it completes", checks: Object.values(DET), run: runDet01 }];
