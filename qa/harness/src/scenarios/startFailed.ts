import { waitForMainWindow } from "../app/screens.ts";
import type { AppSession } from "../app/session.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { waitForToast } from "./steps/dialogs.ts";

const SCREEN = 'FEATURES §F-5.1 Engine connection: "Start failed | Full-window error: cause in one sentence …, **Restart engine**, **View log**, **Save diagnostics…** … and the cause\'s action below"; "until it is, the Start failed screen has neither **Save diagnostics…** nor **Report a problem**"';
const CONFIG = 'FEATURES §F-5.1 Engine connection: "Invalid configuration | **Start with default settings**: renames `config.toml` to `config.toml.broken-{date}` and starts; then a toast "Started with default settings. Your previous settings were saved as {file}." with **Reveal**"';
const NEWER = 'FEATURES §F-5.1 Engine connection: "Database newer than this engine | Message "This version is older than your data. Update Bitwire." with **Check for updates**; no restart offered"; "On the older-than-your-data screen the message is the heading … **Check for updates** shows its result under the message as **Check now** does"';
const ENGLISH = "#391 (Lead B, 2026-12-24): the screen reads its text from the string catalogue; nothing a person sees differs in English, `<html lang>` is `en`, and a release build never shows a message id";
const TITLE = "Bitwire couldn't start the engine.";
const OLDER = "This version is older than your data. Update Bitwire.";

const spec = (id: string, docRefs: string[], expected: string): CheckSpec => ({ id, docRefs, expected, severityIfFail: "S2" });
const CHECKS = {
  config: spec("1.1", [SCREEN, CONFIG, ENGLISH], `with a config.toml the engine refuses, the window shows the heading "${TITLE}", a cause that starts "Your settings are invalid:", and exactly the buttons Restart engine and Start with default settings; <html lang> is en and no message id shows`),
  defaults: spec("1.2", [CONFIG], "Start with default settings brings the main window, connected, with a toast that starts \"Started with default settings. Your previous settings were saved as config.toml.broken-\" and has Reveal; the file is renamed so"),
  newer: spec("2.1", [NEWER, ENGLISH], `with a database of a newer schema, the heading is "${OLDER}", the only button is Check for updates, and no message id shows`),
  check: spec("2.2", [NEWER], "Check for updates there does as Settings → General's Check now does on this build: it is off, or it shows a result under the message"),
  other: spec("3.1", [SCREEN, ENGLISH], `with a database file the engine cannot open, the heading is "${TITLE}", the cause is one sentence, and the only button is Restart engine`),
  restart: spec("3.2", [SCREEN], "once the file can be opened again, Restart engine brings the main window, connected, within 30 s"),
};

/** The marks the catalogue puts around a value so it keeps its own direction; a person does not see them. */
const ISOLATES = /[\u2066-\u2069]/g;

type Button = { label: string; isOff: boolean };
type Screen = { title: string; paragraphs: string[]; buttons: Button[]; lang: string };

const readScreen = (app: AppSession) =>
  app.browser.execute(() => {
    const root = document.querySelector(".start-failed");
    if (!root) return null;
    const buttons = [...root.querySelectorAll("button")].map((button) => ({ label: button.textContent?.trim() ?? "", isOff: button.disabled }));
    return { title: root.querySelector("h1")?.textContent?.trim() ?? "", paragraphs: [...root.querySelectorAll("p")].map((line) => line.textContent?.trim() ?? ""), buttons, lang: document.documentElement.lang };
  }) as Promise<Screen | null>;

const describe = (screen: Screen) =>
  `heading: ${screen.title}\nparagraphs: ${screen.paragraphs.join(" / ") || "(none)"}\nbuttons: ${screen.buttons.map((button) => `${button.label}${button.isOff ? " (off)" : ""}`).join(" / ")}\n<html lang>: ${screen.lang}`;
const labels = (screen: Screen) => screen.buttons.map((button) => button.label).join("|");
/** A catalogue id shown where its message should be, such as `engine-restart`. */
const hasMessageId = (screen: Screen) => /\b[a-z]+(-[a-z]+)+\b/.test([screen.title, ...screen.buttons.map((button) => button.label)].join(" "));

/** Ends the window and every engine, so the next launch starts the engine anew. */
async function endAll(context: ScenarioContext): Promise<void> {
  await context.closeApp();
  await context.guest.exec("pkill -x bitwire-desktop; pkill -x bitwired; sleep 2; true");
}

async function failedScreen(context: ScenarioContext): Promise<{ app: AppSession; screen: Screen }> {
  const app = await context.launchedApp();
  const screen = await waitFor("the Start failed screen", 60_000, async () => (await readScreen(app)) ?? undefined);
  return { app, screen };
}

const click = (app: AppSession, label: string) => app.browser.$(".start-failed").$(`button=${label}`).click();
const sqlite = (context: ScenarioContext, database: string, statement: string) =>
  context.guest.exec(`python3 -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); print(c.execute(sys.argv[2]).fetchall()); c.commit()" '${database}' "${statement}"`);

async function stepConfig(context: ScenarioContext, configFile: string): Promise<boolean> {
  await context.guest.exec(`mkdir -p "$(dirname ${configFile})" && printf '[connections]\\nper_job = 99\\n' > ${configFile}`);
  const { app, screen } = await failedScreen(context);
  const isMet = screen.title === TITLE && (screen.paragraphs[0] ?? "").startsWith("Your settings are invalid:") && labels(screen) === "Restart engine|Start with default settings" && screen.lang === "en" && !hasMessageId(screen);
  context.record.verify(CHECKS.config, { isMet, observed: `config.toml written at ${configFile.replace("/home/qa", "~")}: [connections] per_job = 99\n${describe(screen)}`, evidence: await context.evidence.step("step1-invalid-configuration", app) });
  await click(app, "Start with default settings").catch(() => undefined);
  const shown = await waitForToast(app.browser, 30_000).catch(() => "(no toast within 30 s)");
  const toast = shown.replace(ISOLATES, "");
  const isConnected = await waitForMainWindow(app, 30_000).catch(() => false);
  const files = (await context.guest.exec(`ls "$(dirname ${configFile})"`)).trim().replaceAll("\n", ", ");
  const isRenamed = files.includes("config.toml.broken-") && !files.split(", ").includes("config.toml");
  const isToast = toast.startsWith("Started with default settings. Your previous settings were saved as config.toml.broken-") && toast.includes("Reveal");
  context.record.verify(CHECKS.defaults, { isMet: isToast && isConnected === true && isRenamed, observed: `toast: ${toast.replaceAll("\n", " | ")}\ninvisible direction marks around the file name (U+2068, U+2069), left out above: ${shown.length - toast.length}\nmain window connected: ${isConnected === true ? "yes" : "no"}\nthe config folder holds: ${files}`, evidence: await context.evidence.step("step1-default-settings", app) });
  return isMet;
}

async function stepNewer(context: ScenarioContext, database: string): Promise<boolean> {
  await endAll(context);
  const added = await sqlite(context, database, "INSERT INTO refinery_schema_history SELECT max(version)+1, 'qa_newer', '2026-12-24T00:00:00Z', '0' FROM refinery_schema_history RETURNING version");
  const { app, screen } = await failedScreen(context);
  const isMet = screen.title === OLDER && labels(screen) === "Check for updates" && !hasMessageId(screen);
  context.record.verify(CHECKS.newer, { isMet, observed: `a row for one schema version more was added to the database's history (version ${added.trim()})\n${describe(screen)}`, evidence: await context.evidence.step("step2-newer-data", app) });
  const button = screen.buttons[0];
  if (button && !button.isOff) await click(app, "Check for updates").catch(() => undefined);
  await new Promise((resolve) => setTimeout(resolve, 8_000));
  const after = (await readScreen(app)) ?? screen;
  const isChecked = (button?.isOff ?? false) || after.paragraphs.length > 0;
  context.record.verify(CHECKS.check, { isMet: isChecked, observed: `the button before the click: ${button ? `${button.label}${button.isOff ? " (off, so not clicked)" : ""}` : "(none)"}\n8 s later:\n${describe(after)}`, evidence: await context.evidence.step("step2-check-for-updates", app) });
  await endAll(context);
  await sqlite(context, database, "DELETE FROM refinery_schema_history WHERE name = 'qa_newer'");
  return isMet;
}

async function stepOther(context: ScenarioContext, database: string): Promise<boolean> {
  await context.guest.exec(`chmod 000 ${database}`);
  const { app, screen } = await failedScreen(context);
  const cause = screen.paragraphs[0] ?? "";
  const isMet = screen.title === TITLE && cause.length > 0 && labels(screen) === "Restart engine" && !hasMessageId(screen);
  context.record.verify(CHECKS.other, { isMet, observed: `the database file's permissions set to 000\n${describe(screen)}`, evidence: await context.evidence.step("step3-cannot-open", app) });
  await context.guest.exec(`chmod 600 ${database}`);
  await click(app, "Restart engine").catch(() => undefined);
  const isConnected = await waitForMainWindow(app, 30_000).catch(() => false);
  context.record.verify(CHECKS.restart, { isMet: isConnected === true, observed: `permissions set back to 600, Restart engine clicked; main window connected within 30 s: ${isConnected === true ? "yes" : "no"}`, evidence: await context.evidence.step("step3-restarted", app) });
  return isMet && isConnected === true;
}

async function runApp22(context: ScenarioContext): Promise<boolean> {
  await waitForMainWindow(await context.launchedApp(), 60_000);
  await endAll(context);
  const database = (await context.guest.exec("find /home/qa/.local /home/qa/.config -name bitwire.db 2>/dev/null | head -1")).trim();
  if (!database) throw new Error("no bitwire.db under ~/.local or ~/.config after a first start");
  const configFile = `${database.replace(/\/[^/]+$/, "").replace("/.local/share/", "/.config/")}/config.toml`;
  const isConfigMet = await stepConfig(context, configFile);
  const isNewerMet = await stepNewer(context, database);
  return (await stepOther(context, database)) && isConfigMet && isNewerMet;
}

export const START_FAILED_SCENARIOS: Scenario[] = [
  { id: "QA-APP-22", title: "The Start failed screen for three causes, in English", checks: Object.values(CHECKS), run: runApp22 },
];
