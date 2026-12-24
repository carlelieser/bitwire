import { chooseSection, openSettings, sectionList, settingsHandles, type SectionView } from "../app/settings.ts";
import { waitForMainWindow } from "../app/screens.ts";
import { press, typeText } from "../app/ui.ts";
import { checkRaise } from "./steps/settingsRaise.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { DEFAULT_SECTIONS, describeSection, differences, engineDifferences } from "./steps/settingsDefaults.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const SETTINGS = "FEATURES §F-5.1 Settings";
const TODO_SECTIONS = 'docs/TODO.md Settings window: "Sections for Proxies, Browser integration, Privacy, and Plugins | Their features | With each feature"';
const LISTED = 'FEATURES §F-5.1 table, Settings: "General, appearance, notifications, downloads, connections, limits, proxies, browser integration, categories, privacy, plugins (v0.2+), advanced"';
const LAYOUT = `${SETTINGS}, Layout: "Section list on the left (200 pt) with a search field filtering settings; section content on the right"`;
const RESET = `${SETTINGS}, Reset: "Each section ends with **Restore defaults**, behind a confirmation dialog"`;

/** The sections main says are built: FEATURES' list, in its order, without those TODO still names. */
const BUILT_SECTIONS = ["General", "Appearance", "Notifications", "Downloads", "Connections", "Limits", "Categories", "Advanced"];

const SET00 = {
  sections: spec("1.1", [LISTED, TODO_SECTIONS], `the section list is ${BUILT_SECTIONS.join(", ")}, in that order`, "S3"),
  search: spec("1.2", [LAYOUT], 'typing "Download folder" in the search field leaves General alone in the list; clearing it restores the list', "S3"),
  content: spec("2.1", [LAYOUT, RESET], "every listed section shows content on the right and ends with Restore defaults", "S3"),
};

/** One check per documented section, 2.1 to 2.7, in the documentation's order. */
const SECTION_SPECS = new Map(
  DEFAULT_SECTIONS.map((section, index) => [section.label, spec(`2.${index + 1}`, section.docRefs, `${section.label}: ${section.rows.map((row) => `${row.label} = ${row.shown}`).join("; ")}`, "S3")]),
);

const SET40 = {
  window: spec("1.1", [`${SETTINGS}, Window: "Separate, 760 × 560 pt, centered, single instance; opened by \`⌘,\` / \`Ctrl+,\`, the tray, or the app menu"`], "Ctrl+, opens a separate settings window, and a second Ctrl+, opens no other", "S2"),
  raise: spec("1.2", ['P-52 (QA-QB4), to be FEATURES §F-5.1 Settings, Window: "opening it while it is open brings it to the front with focus, by the system\'s activation request where focus is guarded (Wayland\'s `xdg-activation`), and asks for attention if even that is refused."'], "with Settings open behind the main window, Ctrl+, in the main window gives Settings the keyboard focus within 5 s", "S3"),
  restore: spec("2.8", [RESET], "every section ends with Restore defaults", "S3"),
  engine: spec("3.1", [`${SETTINGS}, Accept: "every control's change is observable through \`settings.get\` within 1 s"`], "each engine key's value in settings.get equals the documented default its control shows", "S2"),
};

type Opened = { context: ScenarioContext; main: string };

async function openFromMain(context: ScenarioContext): Promise<Opened> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  const main = await openSettings({ app, hypervisor: context.hypervisor }, 10_000);
  return { context, main };
}

/** Opens each listed section in turn and reads it, with its evidence. */
async function readSections(context: ScenarioContext, labels: string[]): Promise<Map<string, SectionView>> {
  const app = await context.launchedApp();
  const views = new Map<string, SectionView>();
  for (const label of labels) {
    const view = await chooseSection({ app, hypervisor: context.hypervisor }, label, 5_000);
    await context.evidence.step(`section-${label.toLowerCase()}`, app);
    views.set(label, view);
  }
  return views;
}

async function searchFor(context: ScenarioContext, text: string): Promise<string[]> {
  const app = await context.launchedApp();
  await app.browser.$('input[aria-label="Search settings"]').click();
  await press(context.hypervisor, ["ctrl", "a"]);
  await (text === "" ? press(context.hypervisor, ["backspace"]) : typeText(context.hypervisor, text));
  const wanted = text === "" ? (labels: string[]) => labels.length > 1 : (labels: string[]) => labels.length === 1;
  let labels: string[] = [];
  await waitFor(`section list after searching "${text}"`, 3_000, async () => {
    labels = (await sectionList(app)).map((entry) => entry.label);
    return wanted(labels) ? true : undefined;
  }).catch(() => undefined);
  return labels;
}

async function runSet00(context: ScenarioContext): Promise<boolean> {
  const { record } = context;
  const app = await context.launchedApp();
  await openFromMain(context);
  const shots = await context.evidence.step("step1-settings", app);
  const labels = (await sectionList(app)).map((entry) => entry.label);
  const isListRight = JSON.stringify(labels) === JSON.stringify(BUILT_SECTIONS);
  record.verify(SET00.sections, { isMet: isListRight, observed: `section list: ${labels.join(", ")}`, evidence: shots });
  const found = await searchFor(context, "Download folder");
  const searchShots = await context.evidence.step("step1-search", app);
  const cleared = await searchFor(context, "");
  const isSearchRight = JSON.stringify(found) === '["General"]' && JSON.stringify(cleared) === JSON.stringify(labels);
  record.verify(SET00.search, { isMet: isSearchRight, observed: `searching: ${found.join(", ")}\ncleared: ${cleared.join(", ")}`, evidence: searchShots });
  const views = await readSections(context, labels);
  const lacking = [...views].filter(([, view]) => view.settings.length === 0 || !view.hasRestore).map(([label, view]) => `${label}: ${view.settings.length} rows, Restore defaults ${view.hasRestore ? "shown" : "absent"}`);
  const observed = [...views].map(([label, view]) => `${label}: ${view.settings.map((setting) => setting.label).join(", ")}${view.hasRestore ? " · Restore defaults" : ""}`);
  record.verify(SET00.content, { isMet: lacking.length === 0, observed: observed.join("\n"), evidence: [] });
  return labels.length > 0 && isSearchRight;
}

async function checkSingleInstance(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const first = await settingsHandles(app);
  await press(context.hypervisor, ["ctrl", "comma"]);
  const all = await waitFor("no second settings window", 3_000, async () => ((await settingsHandles(app)).length > 1 ? true : undefined)).then(
    () => settingsHandles(app),
    () => settingsHandles(app),
  );
  const handles = await app.browser.getWindowHandles();
  const shots = await context.evidence.step("step1-settings-window", app);
  await app.browser.switchToWindow(first[0] ?? handles[0] ?? "");
  const isSingle = first.length === 1 && all.length === 1 && handles.length === 2;
  context.record.verify(SET40.window, { isMet: isSingle, observed: `window handles: ${handles.length}; settings windows after the second Ctrl+,: ${all.length}`, evidence: shots });
  return isSingle;
}

async function runSet40(context: ScenarioContext): Promise<boolean> {
  const { record } = context;
  await openFromMain(context);
  await checkSingleInstance(context);
  const views = await readSections(context, DEFAULT_SECTIONS.map((section) => section.label));
  let isAllDefault = true;
  for (const section of DEFAULT_SECTIONS) {
    const view = views.get(section.label);
    const wrong = view ? differences(section, view) : ["section not shown"];
    const check = SECTION_SPECS.get(section.label);
    if (!check) continue;
    isAllDefault = record.verify(check, { isMet: wrong.length === 0, observed: `${wrong.length ? `differs: ${wrong.join("; ")}\n` : ""}${view ? describeSection(view) : ""}`, evidence: [`section-${section.label.toLowerCase()}.frame.png`] }) && isAllDefault;
  }
  const withoutRestore = [...views].filter(([, view]) => !view.hasRestore).map(([label]) => label);
  record.verify(SET40.restore, { isMet: withoutRestore.length === 0, observed: withoutRestore.length ? `no Restore defaults in: ${withoutRestore.join(", ")}` : "every section ends with Restore defaults", evidence: [] });
  const engineWrong = await engineDifferences(context);
  record.verify(SET40.engine, { isMet: engineWrong.differences.length === 0, observed: `${engineWrong.differences.join("; ") || "every key at its documented default"}\n${engineWrong.shown}`, evidence: [] });
  await checkRaise(context, SET40.raise);
  return isAllDefault;
}

const ADAPTERS = 'FEATURES §F-6.1: "All built-in protocols, storage, and post-steps are adapters behind core ports. The person never meets adapters as such: they see the protocols of F-2, and a plugin\'s adapters under that plugin in Settings → Plugins (F-6.2)."';

const ADP01 = {
  list: spec("1.1", [ADAPTERS], "Settings → Advanced shows no list of adapters", "S3"),
  only: spec("1.2", [ADAPTERS], 'searching the settings for "adapter" finds no section', "S3"),
};

async function runAdp01(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await openFromMain(context);
  const view = (await readSections(context, ["Advanced"])).get("Advanced");
  const text = view?.text ?? "";
  const hasList = /\bAdapters\b/.test(text);
  context.record.verify(ADP01.list, { isMet: !hasList, observed: `${hasList ? "an Adapters list" : "no Adapters list"}; Advanced shows:\n${text}`, evidence: ["section-advanced.frame.png", "section-advanced.window.png", "section-advanced.text.txt"] });
  const found = await searchFor(context, "adapter");
  const shots = await context.evidence.step("step1-search-adapter", app);
  context.record.verify(ADP01.only, { isMet: found.length === 0, observed: `sections found for "adapter": ${found.join(", ") || "none"}\n${await app.text()}`, evidence: shots });
  return !hasList && found.length === 0;
}

export const SETTINGS_SCENARIOS: Scenario[] = [
  { id: "QA-SET-00", title: "The sections the Settings window has", checks: Object.values(SET00), run: runSet00 },
  { id: "QA-SET-40", title: "Every section shows the documented defaults", checks: [SET40.window, ...SECTION_SPECS.values(), SET40.restore, SET40.engine], run: runSet40 },
  { id: "QA-ADP-01", title: "Adapters are not shown as such", checks: Object.values(ADP01), run: runAdp01 },
];
