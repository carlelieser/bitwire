import { type CommandRunner, EngineReader, EngineUnavailableError, type JobView } from "../../guest/engine.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";

/** The engine's read-only view for evidence and for waiting on documented conditions (never for driving). */
export function engineOf(context: ScenarioContext, runner: CommandRunner = context.guest): EngineReader {
  const appPath = context.config.guest.appPath;
  return new EngineReader(runner, appPath.slice(0, appPath.lastIndexOf("/")));
}

type JobCondition = { label: string; boundMs: number; isMet: (job: JobView) => boolean };

/** Waits on the engine's view of the named job; an engine that is not answering yet counts as "not yet". */
export function waitForJobIn(engine: EngineReader, name: string, condition: JobCondition): Promise<JobView> {
  return waitFor(`${name}: ${condition.label}`, condition.boundMs, async () => {
    const jobs = await engine.jobs().catch((error: Error) => {
      if (error instanceof EngineUnavailableError) return [];
      throw error;
    });
    const job = jobs.find((candidate) => candidate.name === name);
    return job && condition.isMet(job) ? job : undefined;
  });
}

/** Waits until the job with this name satisfies the condition; returns it then. */
export function waitForJob(
  context: ScenarioContext,
  name: string,
  condition: JobCondition,
): Promise<JobView> {
  return waitForJobIn(engineOf(context), name, condition);
}

/** Waits until the named job is in the engine state. */
export function waitForState(context: ScenarioContext, name: string, state: string, boundMs: number): Promise<JobView> {
  return waitForJob(context, name, { label: `state ${state}`, boundMs, isMet: (job) => job.state === state });
}

/** Waits until the named job has fetched more than the fraction of its size. */
export function waitForProgress(context: ScenarioContext, name: string, fraction: number, boundMs: number) {
  const isPast = (job: JobView) => Boolean(job.totalBytes) && job.completedBytes > fraction * (job.totalBytes ?? 0);
  return waitForJob(context, name, { label: `progress above ${fraction * 100} %`, boundMs, isMet: isPast });
}

/** The job list row for a file name, as WebDriver sees it. */
export function rowFor(app: { browser: WebdriverIO.Browser }, name: string) {
  return app.browser.$(`//div[@role="row" and contains(@class,"job-row")][.//div[@title=${xpathText(name)}]]`);
}

/** The text of one column's cell in a job's row, by the column header's label. */
export async function cellText(app: { browser: WebdriverIO.Browser }, name: string, column: string): Promise<string> {
  return app.browser.execute(readCell, name, column);
}

/** Runs in the window: the text of the named row's cell under the column label. */
export function readCell(fileName: string, label: string): string {
  const headers = [...document.querySelectorAll('[role="columnheader"]')].map((h) => (h as HTMLElement).innerText.trim());
  const index = headers.indexOf(label);
  const rows = [...document.querySelectorAll(".job-row")];
  const row = rows.find((candidate) => candidate.querySelector(`[title="${CSS.escape(fileName)}"]`));
  const cell = row?.querySelectorAll('[role="gridcell"]')[index] as HTMLElement | undefined;
  return index < 0 ? `(no ${label} column)` : (cell?.innerText.trim() ?? "(no row)");
}

/** How long the window may take to show what the engine already reports (no documented figure; generous). */
export const UI_BOUND_MS = 5_000;

/** Waits until the window shows the row's cell matching the pattern; returns its text and how long it took. */
export async function waitForCell(app: { browser: WebdriverIO.Browser }, cell: { name: string; column: string }, until: { pattern: RegExp; boundMs: number }) {
  const startedAt = Date.now();
  const text = await waitFor(`${cell.name}: ${cell.column} matches ${until.pattern}`, until.boundMs, async () => {
    const shown = await cellText(app, cell.name, cell.column);
    return until.pattern.test(shown) ? shown : undefined;
  }).catch(async () => cellText(app, cell.name, cell.column));
  return { text, afterMs: Date.now() - startedAt };
}

/** Visible names of the job list's columns. */
export function columnLabels(app: { browser: WebdriverIO.Browser }): Promise<string[]> {
  return app.browser.execute(() =>
    [...document.querySelectorAll('[role="columnheader"]')].map((header) => (header as HTMLElement).innerText.trim()),
  );
}

function xpathText(text: string): string {
  return text.includes('"') ? `'${text}'` : `"${text}"`;
}
