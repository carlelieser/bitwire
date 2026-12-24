import { waitForMainWindow } from "../app/screens.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog, machineOf, waitForGone } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { waitForState } from "./steps/jobs.ts";
import { queryPalette, type PaletteView } from "./steps/palette.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const TABLE = "FEATURES §F-5.1 Command palette";
const MATCHING = `${TABLE}, Matching: "The **Downloads** group is the exception: the engine's search (F-3.4), by the words of a job's name, URL, and host, each word of the query matching the start of a word, and the newest five matches first"`;
const DOWNLOADS = `${TABLE}: "**Downloads** (up to 5 jobs; choosing one selects it and opens the detail pane"`;
const WORDS = `${TABLE}: "a query of some of a name's letters, such as "ubnt", no longer finds ubuntu.iso (a word of the query must start a word of the job, so "ubu" and "ubuntu" still do), and a host matches the jobs from that host"`;
const NO_MATCH = `${TABLE}: "No match shows one row, "Search downloads for '{query}'", which closes the palette and fills the job list's search field."`;
const CHOSEN = `${TABLE}: "Choosing it, by \`Enter\` or a click, closes the palette, gives focus back as for any item, then replaces whatever the field held with that text and puts the focus in the field"`;
const FIRST = `P-96, for ${TABLE}, Keyboard: "After each change of the query the first row that can be chosen is highlighted, also when a group arrives later and is placed above; once the person moves the highlight, results that arrive keep it on their row."`;
const URL = `${TABLE}, input table: "A URL | "Add {url}" (add dialog, prefilled)"`;

const PAL3 = {
  found: spec("1.1", [MATCHING, DOWNLOADS], "typing sma lists small.bin under a Downloads heading", "S2"),
  first: spec("1.2", [FIRST], "once the list for sma has held still, the highlighted row is the first row, small.bin", "S3"),
  chosen: spec("2.1", [DOWNLOADS], "Enter on it closes the palette, selects small.bin in the list and shows it in the detail pane", "S2"),
  inside: spec("3.1", [WORDS], "typing mll (letters inside small) lists no download", "S3"),
  host: spec("4.1", [WORDS, MATCHING], "typing the fixture host lists the three downloads from it under Downloads, newest first: file.iso, report été.pdf, small.bin", "S3"),
  none: spec("5.1", [NO_MATCH], "typing zzzz leaves one row, Search downloads for 'zzzz', and the count reads No matches", "S3"),
  search: spec("6.1", [NO_MATCH, CHOSEN], "Enter closes the palette; the list's search field holds zzzz and has the focus", "S2"),
  link: spec("7.1", [URL], "typing a link puts Add {that link} first", "S2"),
  add: spec("8.1", [URL], "Enter opens the add dialog with the link in its links field", "S2"),
};

/** Added one at a time, so which is newest is not in doubt. */
const FIXTURES = [
  { id: "FX-SMALL", name: "small.bin" },
  { id: "FX-CD", name: "report été.pdf" },
  { id: "FX-SIDECAR", name: "file.iso" },
];
const HOST = "10.0.2.100";

const downloadsOf = (view: PaletteView) => view.groups.find((group) => group.heading === "Downloads")?.rows ?? [];
const shown = (view: PaletteView) => `headings: ${view.headings.join(" | ") || "(none)"}\nrows: ${view.rows.join(" | ")}\nDownloads: ${downloadsOf(view).join(" | ") || "(none)"}\nstatus: "${view.status}"`;

async function close(context: ScenarioContext): Promise<void> {
  await press(context.hypervisor, ["esc"]);
  await waitForGone((await context.launchedApp()).browser, ".palette", 3_000);
}

/** Runs in the window: what is selected in the list, what the detail pane names, and the search field. */
function readWindow() {
  const field = document.querySelector<HTMLInputElement>(".search-input");
  return {
    selected: [...document.querySelectorAll('.job-row[aria-selected="true"] [title]')].map((cell) => cell.getAttribute("title") ?? "").filter(Boolean).slice(0, 1).join(""),
    detail: document.querySelector(".detail-pane h2")?.textContent?.trim() ?? "(no detail pane)",
    search: field?.value ?? "(no search field)",
    isSearchFocused: field !== null && document.activeElement === field,
    links: document.querySelector<HTMLTextAreaElement>("#add-inputs")?.value ?? "(no add dialog)",
  };
}

async function findAndChoose(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const found = await queryPalette(context, "sma");
  context.record.verify(PAL3.found, { isMet: downloadsOf(found).includes("small.bin"), observed: shown(found), evidence: await context.evidence.step("step1-sma", app) });
  context.record.verify(PAL3.first, { isMet: found.activeIndex === 0 && found.rows[0] === "small.bin", observed: `${shown(found)}\nhighlighted: row ${found.activeIndex + 1}, "${found.rows[found.activeIndex] ?? ""}"`, evidence: [] });
  const index = found.rows.indexOf("small.bin");
  for (let step = 0; step < Math.abs(index - found.activeIndex); step += 1) await press(context.hypervisor, [index > found.activeIndex ? "down" : "up"]);
  await press(context.hypervisor, ["ret"]);
  const isGone = await waitForGone(app.browser, ".palette", 3_000).then(() => true, () => false);
  const seen = await waitFor("the detail pane to show small.bin", 3_000, async () => (await app.browser.execute(readWindow).then((window) => (window.detail === "small.bin" ? window : undefined)))).catch(() => app.browser.execute(readWindow));
  context.record.verify(PAL3.chosen, { isMet: isGone && seen.selected === "small.bin" && seen.detail === "small.bin", observed: `small.bin was row ${index + 1} of the list and the highlight was on row ${found.activeIndex + 1} ("${found.rows[found.activeIndex] ?? ""}") once the list settled; the arrow keys moved it to small.bin where needed; palette gone: ${isGone}\nselected row: ${seen.selected || "(none)"}; detail pane: ${seen.detail}`, evidence: await context.evidence.step("step2-chosen", app) });
}

async function wordStarts(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const inside = await queryPalette(context, "mll");
  context.record.verify(PAL3.inside, { isMet: downloadsOf(inside).length === 0, observed: shown(inside), evidence: await context.evidence.step("step3-mll", app) });
  await close(context);
  const host = await queryPalette(context, HOST);
  const wanted = FIXTURES.map((fixture) => fixture.name).reverse();
  context.record.verify(PAL3.host, { isMet: downloadsOf(host).join("|") === wanted.join("|"), observed: shown(host), evidence: await context.evidence.step("step4-host", app) });
  await close(context);
}

async function searchFallback(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const none = await queryPalette(context, "zzzz");
  context.record.verify(PAL3.none, { isMet: none.rows.join("|") === "Search downloads for 'zzzz'" && none.status === "No matches", observed: shown(none), evidence: await context.evidence.step("step5-zzzz", app) });
  await press(context.hypervisor, ["ret"]);
  const isGone = await waitForGone(app.browser, ".palette", 3_000).then(() => true, () => false);
  const seen = await waitFor("the search field to hold zzzz", 2_000, async () => (await app.browser.execute(readWindow).then((window) => (window.search === "zzzz" ? window : undefined)))).catch(() => app.browser.execute(readWindow));
  context.record.verify(PAL3.search, { isMet: isGone && seen.search === "zzzz" && seen.isSearchFocused, observed: `palette gone: ${isGone}; the search field holds "${seen.search}", focused=${seen.isSearchFocused}`, evidence: await context.evidence.step("step6-search", app) });
}

async function addLink(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const link = fixtureUrl("FX-SMALL");
  const typed = await queryPalette(context, link);
  context.record.verify(PAL3.link, { isMet: typed.rows[0] === `Add ${link}`, observed: shown(typed), evidence: await context.evidence.step("step7-link", app) });
  await press(context.hypervisor, ["ret"]);
  const seen = await waitFor("the add dialog's links field", 5_000, async () => (await app.browser.execute(readWindow).then((window) => (window.links === "(no add dialog)" ? undefined : window)))).catch(() => app.browser.execute(readWindow));
  context.record.verify(PAL3.add, { isMet: seen.links.trim() === link, observed: `the add dialog's links field holds: ${seen.links}`, evidence: await context.evidence.step("step8-add", app) });
}

async function runPal03(context: ScenarioContext): Promise<boolean> {
  const machine = await machineOf(context);
  await waitForMainWindow(machine.app, 30_000);
  // No focusWindow here: the add dialog's helper clicks the title bar itself, and two clicks close together are a double click, which un-maximises the window.
  for (const fixture of FIXTURES) {
    await addThroughDialog(context, [fixtureUrl(fixture.id)], `add-${fixture.id}`);
    await waitForState(context, fixture.name, "complete", 60_000);
  }
  await findAndChoose(context);
  await wordStarts(context);
  await searchFallback(context);
  await addLink(context);
  return true;
}

export const PALETTE_FIND_SCENARIOS: Scenario[] = [
  { id: "QA-PAL-03", title: "Find a download, add a link, and search from the palette", checks: Object.values(PAL3), run: runPal03 },
];
