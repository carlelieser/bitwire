import { waitForMainWindow, type Machine } from "../app/screens.ts";
import { chooseSection, openSettings } from "../app/settings.ts";
import { press, typeText } from "../app/ui.ts";
import { fixtureById } from "../fixtures/catalog.ts";
import { guestSha256 } from "../guest/files.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { addThroughDialog, clickConfirmButton, describeConfirm, readConfirm, waitForGone } from "./steps/dialogs.ts";
import { expectedDigest, fixtureUrl } from "./steps/files.ts";
import { engineOf, waitForState } from "./steps/jobs.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const DOWNLOADS = "FEATURES §F-5.1 Settings, Downloads";
const ROW = `${DOWNLOADS}: "Keep history | Select: Forever, Days…, Items… (number field for the last two); a value that would remove downloads now asks first (Confirmation dialogs) | Forever | \`history.retention\`"`;
const NO_NUMBER = `${DOWNLOADS}: "Choosing Days… or Items… with no number yet sends nothing until one is entered, applied on \`Enter\` or when the field is left"`;
const NO_ASK = `${DOWNLOADS}: "A value that would remove no download, now or once the clock is confirmed, is set without asking."`;
const FORM = 'FEATURES §F-3.4 Retention: "`forever`, `<N>d` (1 to 36500 days), or `<N> items` (1 to 1000000; `1 item` too), in any case; it reads back in that form, `1 item` for one."';
const ASKS = 'FEATURES §F-5.1 Confirmation dialogs, Keep history: "Remove all but the last download from history?"; one: "1 download will be removed from history. The file stays."; **Keep current setting** / **Remove from history**';
const SAFE = 'FEATURES §F-5.1 Confirmation dialogs: "The safe button is the default and answers `Enter` and `Esc`"';

export const KEY = "history.retention";
export const COUNT_FIELD = ".setting-keep input";

const SET44 = {
  starts: spec("1.1", [ROW], "Keep history shows Forever with no number field, and history.retention is forever", "S3"),
  unsent: spec("2.1", [NO_NUMBER], "after choosing Items…, a number field shows and history.retention is still forever", "S3"),
  quiet: spec("3.1", [NO_ASK, FORM], "5 and Enter sets history.retention to 5 items within 1 s with no dialog; both downloads are still listed", "S2"),
  asks: spec("4.1", [ASKS, SAFE], "1 and Enter asks Remove all but the last download from history?, with the one-download text, Keep current setting focused and Remove from history", "S2"),
  kept: spec("5.1", [ASKS], "Keep current setting leaves history.retention at 5 items and both downloads listed", "S1"),
  removed: spec("6.1", [ASKS, FORM], "Remove from history sets history.retention to 1 item; one download is left in the engine's list, and both files are still on disk with their fixtures' SHA-256", "S1"),
};

export type Seen = { shown: string; hasNumber: boolean; number: string; retention: unknown; jobs: string[]; message: string };

/** Runs in the Settings window: the Keep history row as it shows. */
function readRow(): { shown: string; hasNumber: boolean; number: string; message: string } {
  const keep = document.querySelector(".setting-keep");
  const input = keep?.querySelector("input");
  return {
    shown: keep?.querySelector(".bw-select")?.textContent?.trim() ?? "",
    hasNumber: input instanceof HTMLInputElement,
    number: input instanceof HTMLInputElement ? input.value : "",
    message: document.getElementById("history.retention-message")?.textContent?.trim() ?? "",
  };
}

export async function see(context: ScenarioContext): Promise<Seen> {
  const app = await context.launchedApp();
  const engine = engineOf(context);
  return { ...(await app.browser.execute(readRow)), retention: (await engine.settings())[KEY], jobs: (await engine.jobs()).map((job) => job.name).sort() };
}

export const describe = (seen: Seen) => `select: ${seen.shown}; number field: ${seen.hasNumber ? `"${seen.number}"` : "none"}; under the row: ${seen.message || "(nothing)"}\nhistory.retention: ${JSON.stringify(seen.retention)}\nengine's downloads: ${seen.jobs.join(", ") || "none"}`;

const isConfirmShown = (machine: Machine) => machine.app.browser.$(".bw-confirm").isExisting();

/** Types a number over the field on the real keyboard and presses Enter. */
export async function enterCount(machine: Machine, count: string): Promise<void> {
  await machine.app.browser.$(COUNT_FIELD).click();
  await press(machine.hypervisor, ["ctrl", "a"]);
  await typeText(machine.hypervisor, count);
  await press(machine.hypervisor, ["ret"]);
}

export async function prepare(context: ScenarioContext): Promise<Machine> {
  const app = await context.launchedApp();
  const machine = { app, hypervisor: context.hypervisor };
  await waitForMainWindow(app, 30_000);
  await addThroughDialog(context, [fixtureUrl("FX-SMALL"), fixtureUrl("FX-SIDECAR")], "setup-add");
  await waitForState(context, "small.bin", "complete", 60_000);
  await waitForState(context, "file.iso", "complete", 60_000);
  await openSettings(machine, 10_000);
  await chooseSection(machine, "Downloads", 5_000);
  return machine;
}

async function stepsWithoutAsking(context: ScenarioContext, machine: Machine): Promise<void> {
  const { app } = machine;
  const start = await see(context);
  context.record.verify(SET44.starts, { isMet: start.shown === "Forever" && !start.hasNumber && start.retention === "forever", observed: describe(start), evidence: await context.evidence.step("step1-forever", app) });
  await app.browser.$('.setting-keep .bw-select').click();
  await app.browser.$('//*[@role="option"][normalize-space(.)="Items…"]').click();
  await waitFor("a number field", 5_000, async () => ((await app.browser.$(COUNT_FIELD).isExisting()) ? true : undefined)).catch(() => false);
  await app.browser.pause(1_000);
  const chosen = await see(context);
  context.record.verify(SET44.unsent, { isMet: chosen.hasNumber && chosen.retention === "forever", observed: describe(chosen), evidence: await context.evidence.step("step2-items", app) });
  await enterCount(machine, "5");
  await waitFor("history.retention is 5 items", 1_000, async () => ((await engineOf(context).settings())[KEY] === "5 items" ? true : undefined)).catch(() => false);
  const hasDialog = await isConfirmShown(machine);
  const five = await see(context);
  context.record.verify(SET44.quiet, { isMet: five.retention === "5 items" && !hasDialog && five.jobs.length === 2, observed: `confirmation dialog: ${hasDialog ? "shown" : "none"}\n${describe(five)}`, evidence: await context.evidence.step("step3-five-items", app) });
}

async function stepsAsking(context: ScenarioContext, machine: Machine): Promise<boolean> {
  const { app } = machine;
  await enterCount(machine, "1");
  const dialog = await readConfirm(app.browser, 5_000);
  const isAsked = dialog.title === "Remove all but the last download from history?" && dialog.body === "1 download will be removed from history. The file stays." && JSON.stringify(dialog.buttons.sort()) === '["Keep current setting","Remove from history"]' && dialog.focused === "Keep current setting";
  context.record.verify(SET44.asks, { isMet: isAsked, observed: describeConfirm(dialog), evidence: await context.evidence.step("step4-asks", app) });
  await clickConfirmButton(app.browser, "Keep current setting");
  await waitForGone(app.browser, ".bw-confirm", 5_000);
  const kept = await see(context);
  context.record.verify(SET44.kept, { isMet: kept.retention === "5 items" && kept.jobs.length === 2, observed: describe(kept), evidence: await context.evidence.step("step5-kept", app) });
  await enterCount(machine, "1");
  await readConfirm(app.browser, 5_000);
  await clickConfirmButton(app.browser, "Remove from history");
  await waitForGone(app.browser, ".bw-confirm", 5_000);
  await waitFor("one download left", 5_000, async () => ((await engineOf(context).jobs()).length === 1 ? true : undefined)).catch(() => false);
  const removed = await see(context);
  const small = await guestSha256(context.guest, `${context.config.guest.downloadsDir}/small.bin`);
  const iso = await guestSha256(context.guest, `${context.config.guest.downloadsDir}/file.iso`);
  const hasFiles = small === expectedDigest(fixtureById("FX-SMALL")) && iso === expectedDigest(fixtureById("FX-SIDECAR"));
  const isRemoved = removed.retention === "1 item" && removed.jobs.length === 1 && hasFiles;
  context.record.verify(SET44.removed, { isMet: isRemoved, observed: `${describe(removed)}\nsmall.bin: ${small ?? "missing"}\nfile.iso: ${iso ?? "missing"}`, evidence: await context.evidence.step("step6-removed", app) });
  return isRemoved;
}

async function runSet44(context: ScenarioContext): Promise<boolean> {
  const machine = await prepare(context);
  await stepsWithoutAsking(context, machine);
  const isRemoved = await stepsAsking(context, machine);
  return isRemoved;
}

export const HISTORY_SCENARIOS: Scenario[] = [
  { id: "QA-SET-44", title: "Keep only the last downloads in history", checks: Object.values(SET44), run: runSet44 },
];
