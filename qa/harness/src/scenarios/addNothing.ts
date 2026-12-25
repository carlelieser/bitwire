import { clickDownload, openAddDialog, typeLinks } from "../app/screens.ts";
import type { AppSession } from "../app/session.ts";
import { press } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { machineOf, waitForGone, waitForProbed, waitForSteadyDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { engineOf, waitForState } from "./steps/jobs.ts";

const LINES = 'FEATURES §F-5.1 Add dialog, messages (#409, P-113): "Nothing to add … Beside **Download** | "Nothing to add: these links are already in downloads." when every checked row is a skipped duplicate"; "Beside a disabled **Download**: with no links, "Paste or type a link to download."; with only links that can\'t be downloaded, "None of these links can be downloaded yet."; otherwise, with none checked, "Select a link to download.""';
const FOCUS = "P-113 as Lead B gave it for #409: while a line shows, Download is unavailable but still takes focus by Tab (`aria-disabled`, not disabled) with a visible focus ring; Enter, Space, a click and Ctrl+Enter on it or in the links field add nothing; the line is Download's description";
const TEXT = { empty: "Paste or type a link to download.", unavailable: "None of these links can be downloaded yet.", unchecked: "Select a link to download.", skipped: "Nothing to add: these links are already in downloads." };
/** A made-up magnet link: a torrent row cannot be downloaded yet. */
const MAGNET = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";

const spec = (id: string, docRefs: string[], expected: string): CheckSpec => ({ id, docRefs, expected, severityIfFail: "S3" });
const said = (text: string) => `the line beside Download reads "${text}", and Download is unavailable (aria-disabled, not disabled) and described by the line`;
const CHECKS = {
  empty: spec("1.1", [LINES, FOCUS], `with no link: ${said(TEXT.empty)}`),
  focus: spec("1.2", [FOCUS], "Tab from the links field reaches Download within 12 presses, and it shows a focus ring"),
  keys: spec("1.3", [FOCUS], "Enter and Space on it, a click on it, and Ctrl+Enter in the links field add nothing: the dialog stays open and the engine has no download"),
  magnet: spec("2.1", [LINES], `with only a magnet link: ${said(TEXT.unavailable)}`),
  failed: spec("2.2", [LINES], `with only a link whose probe failed (404): ${said(TEXT.unavailable)}`),
  unchecked: spec("3.1", [LINES], `with one good link, its row unticked: ${said(TEXT.unchecked)}`),
  ticked: spec("3.2", [LINES], "ticked again: no line, and Download is available"),
  skipped: spec("4.1", [LINES], `with only a link that is already a download, on Skip: ${said(TEXT.skipped)}`),
  nothing: spec("4.2", [FOCUS], "Ctrl+Enter in the links field then adds nothing: the dialog stays open and the engine still has one download"),
};

type Footer = { line: string; isAriaDisabled: boolean; isDisabled: boolean; describedBy: string; isFocused: boolean; ring: string; isOpen: boolean; rows: number };

const readFooter = (app: AppSession) =>
  app.browser.execute(() => {
    const field = document.getElementById("add-inputs");
    const dialog = field?.closest('[role="alertdialog"], [role="dialog"]');
    const download = [...(dialog?.querySelectorAll("button") ?? [])].find((button) => button.textContent?.trim() === "Download");
    const style = download ? getComputedStyle(download) : undefined;
    return {
      line: (document.getElementById("add-nothing-to-add") as HTMLElement | null)?.innerText.trim() ?? "",
      isAriaDisabled: download?.getAttribute("aria-disabled") === "true",
      isDisabled: download?.disabled ?? false,
      describedBy: download?.getAttribute("aria-describedby") ?? "",
      isFocused: download !== undefined && document.activeElement === download,
      ring: style ? `outline ${style.outlineStyle} ${style.outlineWidth}; box-shadow ${style.boxShadow.slice(0, 60)}` : "",
      isOpen: field !== null,
      rows: dialog?.querySelectorAll(".add-entry").length ?? 0,
    };
  }) as Promise<Footer>;

const describe = (footer: Footer) =>
  `dialog ${footer.isOpen ? "open" : "closed"}, ${footer.rows} row(s); line: ${footer.line || "(none)"}; Download: aria-disabled ${footer.isAriaDisabled}, disabled ${footer.isDisabled}, described by "${footer.describedBy}", ${footer.isFocused ? `has focus (${footer.ring})` : "no focus"}`;
const isSaid = (footer: Footer, text: string) => footer.line === text && footer.isAriaDisabled && !footer.isDisabled && footer.describedBy === "add-nothing-to-add";

async function judgeLine(context: ScenarioContext, app: AppSession, check: CheckSpec, text: string): Promise<boolean> {
  await waitForSteadyDialog(app, 5_000);
  const footer = await waitFor("the line", 10_000, async () => ((await readFooter(app)).line === text ? readFooter(app) : undefined)).catch(() => readFooter(app));
  const isMet = isSaid(footer, text);
  context.record.verify(check, { isMet, observed: describe(footer), evidence: await context.evidence.step(`check-${check.id}`, app) });
  return isMet;
}

const jobCount = async (context: ScenarioContext) => (await engineOf(context).jobs()).length;

async function stepFocus(context: ScenarioContext, app: AppSession): Promise<boolean> {
  let presses = 0;
  while (presses < 12 && !(await readFooter(app)).isFocused) {
    await press(context.hypervisor, ["tab"]);
    presses += 1;
  }
  const focused = await readFooter(app);
  const hasOutline = !/outline none|outline \S+ 0px/.test(focused.ring.split(";")[0] ?? "outline none");
  const hasRing = focused.isFocused && (hasOutline || !focused.ring.includes("box-shadow none"));
  context.record.verify(CHECKS.focus, { isMet: focused.isFocused && hasRing, observed: `Tab pressed ${presses} time(s)\n${describe(focused)}`, evidence: await context.evidence.step("step1-download-focused", app) });
  await press(context.hypervisor, ["ret"]);
  await press(context.hypervisor, ["spc"]);
  await app.browser.$('[role="alertdialog"]').$("button=Download").click().catch(() => undefined);
  await app.browser.$("#add-inputs").click();
  await press(context.hypervisor, ["ctrl", "ret"]);
  await new Promise((resolve) => setTimeout(resolve, 3_000));
  const after = await readFooter(app);
  const jobs = await jobCount(context);
  const isNothing = after.isOpen && jobs === 0;
  context.record.verify(CHECKS.keys, { isMet: isNothing, observed: `after Enter, Space, a click and Ctrl+Enter: ${describe(after)}\nthe engine has ${jobs} download(s)`, evidence: await context.evidence.step("step1-nothing-added", app) });
  return focused.isFocused && hasRing && isNothing;
}

const BOX = '.add-entry input[type="checkbox"]';

/** Clicks the first row's checkbox until it reads `isWanted`, at most twice; says what each click did. */
async function setTicked(app: AppSession, isWanted: boolean): Promise<string> {
  const said: string[] = [];
  for (let click = 1; click <= 2 && (await app.browser.$(BOX).isSelected()) !== isWanted; click += 1) {
    await app.browser.$(BOX).click();
    await new Promise((resolve) => setTimeout(resolve, 1_000));
    said.push(`click ${click}: the box is ${(await app.browser.$(BOX).isSelected()) ? "ticked" : "unticked"}`);
  }
  return said.join("; ") || "no click needed";
}

async function stepUnchecked(context: ScenarioContext, app: AppSession): Promise<boolean> {
  const machine = await machineOf(context);
  await typeLinks(machine, [fixtureUrl("FX-TINY")]);
  await waitForProbed(app, 15_000);
  await waitForSteadyDialog(app, 5_000);
  await context.evidence.note("step3-unticking.txt", await setTicked(app, false));
  const isUnchecked = await judgeLine(context, app, CHECKS.unchecked, TEXT.unchecked);
  const clicks = await setTicked(app, true);
  await waitForSteadyDialog(app, 5_000);
  const ticked = await readFooter(app);
  const isTicked = ticked.line === "" && !ticked.isAriaDisabled && !ticked.isDisabled;
  context.record.verify(CHECKS.ticked, { isMet: isTicked, observed: `${clicks}\n${describe(ticked)}`, evidence: await context.evidence.step("step3-ticked", app) });
  return isUnchecked && isTicked;
}

async function stepSkipped(context: ScenarioContext, app: AppSession): Promise<boolean> {
  const machine = await machineOf(context);
  await clickDownload(app, 5_000);
  await waitForGone(app.browser, "#add-inputs", 5_000);
  await waitForState(context, "tiny.bin", "complete", 60_000);
  await openAddDialog(machine, 5_000);
  await typeLinks(machine, [fixtureUrl("FX-TINY")]);
  await waitForProbed(app, 15_000);
  const isSkipped = await judgeLine(context, app, CHECKS.skipped, TEXT.skipped);
  await app.browser.$("#add-inputs").click();
  await press(context.hypervisor, ["ctrl", "ret"]);
  await new Promise((resolve) => setTimeout(resolve, 3_000));
  const after = await readFooter(app);
  const jobs = await jobCount(context);
  const isNothing = after.isOpen && jobs === 1;
  context.record.verify(CHECKS.nothing, { isMet: isNothing, observed: `after Ctrl+Enter in the links field: ${describe(after)}\nthe engine has ${jobs} download(s)`, evidence: await context.evidence.step("step4-nothing-added", app) });
  await press(context.hypervisor, ["esc"]);
  return isSkipped && isNothing;
}

async function runAdd21(context: ScenarioContext): Promise<boolean> {
  const machine = await machineOf(context);
  const { app } = machine;
  await openAddDialog(machine, 5_000);
  const results = [await judgeLine(context, app, CHECKS.empty, TEXT.empty), await stepFocus(context, app)];
  await typeLinks(machine, [MAGNET]);
  results.push(await judgeLine(context, app, CHECKS.magnet, TEXT.unavailable));
  await typeLinks(machine, [fixtureUrl("FX-404")]);
  await waitForProbed(app, 15_000).catch(() => undefined);
  results.push(await judgeLine(context, app, CHECKS.failed, TEXT.unavailable));
  results.push(await stepUnchecked(context, app), await stepSkipped(context, app));
  return results.every(Boolean);
}

export const ADD_NOTHING_SCENARIOS: Scenario[] = [
  { id: "QA-ADD-21", title: "The line beside an unavailable Download, and that it adds nothing", checks: Object.values(CHECKS), run: runAdd21 },
];
