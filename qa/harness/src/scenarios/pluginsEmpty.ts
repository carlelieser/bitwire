import { chooseSection, openSettings } from "../app/settings.ts";
import type { AppSession } from "../app/session.ts";
import { press, typeText } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";

const INSTALL = 'FEATURES §F-5.1 Settings, Plugins: "**Install from file…**, which offers only `.bwx` files, installs nothing by itself: it reads the chosen package with `plugin.inspect` and opens the install review … A package Bitwire can\'t read shows "Couldn\'t install {file}: {reason}" under **Install from file…**"';
const LIST = "FEATURES §F-6.2 Plugins and `apps/ui/src/plugins/settings/PluginList.tsx` (#250): the section lists the installed plugins; with none it says \"No plugins installed.\"";
const ENGINE = 'FEATURES §F-5.1 Engine connection: "Engine stopped mid-session | … Restart after 1 s, 2 s, 4 s"; Lead B on #250: the section recovers when the engine returns, without being opened again';
/** A text file with the package's extension: the picker offers it, and it is no package. */
const NOT_A_PACKAGE = "/home/qa/Downloads/notes.bwx";

const spec = (id: string, docRefs: string[], expected: string): CheckSpec => ({ id, docRefs, expected, severityIfFail: "S3" });
const CHECKS = {
  empty: spec("1.1", [LIST, INSTALL], "Settings → Plugins shows Install from file… and, in the list of installed plugins, \"No plugins installed.\""),
  cancelled: spec("2.1", [INSTALL], "Install from file… opens the system's file picker (the button is busy while it is open); Esc closes it and leaves no alert, the button usable, and nothing installed"),
  refused: spec("3.1", [INSTALL], "a .bwx file that is no package, picked there, shows \"Couldn't install notes.bwx: {reason}\" under the button, opens no review, and installs nothing"),
  returned: spec("4.1", [ENGINE], "with the engine ended while the section shows, a new engine runs and the section shows the list again within 60 s, Settings left open"),
};

type Section = { text: string; isBusy: boolean; isButtonShown: boolean; alert: string; empty: string; rows: number; dialogs: number };

const readSection = (app: AppSession) =>
  app.browser.execute(() => {
    const text = (element: Element | null | undefined) => (element instanceof HTMLElement ? element.innerText.trim().replaceAll("\n", " ") : "");
    const button = [...document.querySelectorAll("button")].find((candidate) => candidate.textContent?.trim().startsWith("Install from file"));
    return {
      text: text(document.querySelector("main") ?? document.body).slice(0, 600),
      isBusy: button?.getAttribute("aria-busy") === "true" || button?.disabled === true,
      isButtonShown: button !== undefined,
      alert: text(document.querySelector(".plugin-install [role='alert'], .plugin-install .bw-inline-alert")),
      empty: text(document.querySelector(".plugin-list .settings-empty")),
      rows: document.querySelectorAll(".plugin-list-row").length,
      dialogs: document.querySelectorAll('[role="dialog"], [role="alertdialog"]').length,
    };
  }) as Promise<Section>;

const describe = (section: Section) =>
  `Install from file…: ${section.isButtonShown ? (section.isBusy ? "shown, busy" : "shown") : "not shown"}; alert under it: ${section.alert || "(none)"}; list: ${section.rows} plugin(s)${section.empty ? `, "${section.empty}"` : ""}; dialogs in the window: ${section.dialogs}\nthe window's text: ${section.text}`;

const clickInstall = (app: AppSession) => app.browser.$("button*=Install from file").click();

// While the system picker is open the window answers no WebDriver screenshot, so those pictures are of the screen only.
async function stepCancel(context: ScenarioContext, app: AppSession): Promise<boolean> {
  await clickInstall(app);
  await new Promise((resolve) => setTimeout(resolve, 4_000));
  const open = await readSection(app);
  const shots = await context.evidence.step("step2-picker-open");
  await press(context.hypervisor, ["esc"]);
  const after = await waitFor("the button is usable again", 10_000, async () => ((await readSection(app)).isBusy ? undefined : readSection(app))).catch(() => readSection(app));
  const isMet = open.isBusy && !after.isBusy && after.alert === "" && after.rows === 0 && after.dialogs === 0;
  context.record.verify(CHECKS.cancelled, { isMet, observed: `4 s after the click:\n${describe(open)}\nafter Esc:\n${describe(after)}\nthe picker and the file types it offers are read from the picture`, evidence: [...shots, ...(await context.evidence.step("step2-picker-cancelled", app))] });
  return isMet;
}

/** Leaves no picker open behind a step that failed: Esc, up to three times, while the button is still busy. */
async function closePicker(context: ScenarioContext, app: AppSession): Promise<void> {
  for (let attempt = 0; attempt < 3 && (await readSection(app)).isBusy; attempt += 1) {
    await press(context.hypervisor, ["esc"]);
    await new Promise((resolve) => setTimeout(resolve, 1_500));
  }
}

async function stepRefused(context: ScenarioContext, app: AppSession): Promise<boolean> {
  await context.guest.exec(`printf 'not a package\\n' > ${NOT_A_PACKAGE}`);
  await clickInstall(app);
  await new Promise((resolve) => setTimeout(resolve, 4_000));
  // Ctrl+L opens the picker's location field; typed straight away, the first "/" opens it and the next key is lost.
  await press(context.hypervisor, ["ctrl", "l"]);
  await new Promise((resolve) => setTimeout(resolve, 1_500));
  await typeText(context.hypervisor, NOT_A_PACKAGE);
  await new Promise((resolve) => setTimeout(resolve, 2_000));
  const shots = await context.evidence.step("step3-path-typed");
  await press(context.hypervisor, ["ret"]);
  const after = await waitFor("an alert under the button", 15_000, async () => ((await readSection(app)).alert ? readSection(app) : undefined)).catch(() => readSection(app));
  const isMet = after.alert.startsWith("Couldn't install notes.bwx: ") && after.rows === 0 && after.dialogs === 0;
  context.record.verify(CHECKS.refused, { isMet, observed: `the path ${NOT_A_PACKAGE.replace("/home/qa", "~")} typed into the picker, then Enter:\n${describe(after)}`, evidence: [...shots, ...(await context.evidence.step("step3-refused", app))] });
  await closePicker(context, app);
  return isMet;
}

/** Every engine process as "pid state started"; a process that has ended and was not collected by its parent reads "ended, not collected". */
const engines = async (context: ScenarioContext) =>
  (await context.guest.exec("ps -C bitwired -o pid=,stat=,lstart= || true"))
    .split("\n")
    .map((line) => line.trim().replace(/ +/g, " "))
    .filter(Boolean)
    .map((line) => ({ pid: line.split(" ")[0] ?? "", isRunning: !(line.split(" ")[1] ?? "").startsWith("Z"), line: line.replace(/^(\d+) Z\S* /, "$1 (ended, not collected) ").replace(/^(\d+) [A-Y]\S* /, "$1 running since ") }));
const describeEngines = (found: Awaited<ReturnType<typeof engines>>) => found.map((engine) => engine.line).join(" | ") || "(none)";
const runningPids = (found: Awaited<ReturnType<typeof engines>>) => found.filter((engine) => engine.isRunning).map((engine) => engine.pid);

async function stepEngine(context: ScenarioContext, app: AppSession): Promise<boolean> {
  const before = await engines(context);
  await context.guest.exec("pkill -x bitwired || true");
  const seen: string[] = [];
  for (let second = 1; second <= 6; second += 1) {
    await new Promise((resolve) => setTimeout(resolve, 1_000));
    seen.push(`${second} s: ${(await readSection(app)).text.slice(0, 200)}`);
  }
  const away = await context.evidence.step("step4-engine-ended", app);
  const back = await waitFor("the list again", 60_000, async () => {
    const section = await readSection(app);
    return section.isButtonShown && section.empty !== "" ? section : undefined;
  }).catch(() => readSection(app));
  const after = await engines(context);
  const isMet = back.isButtonShown && back.empty === "No plugins installed." && runningPids(after).length === 1 && !runningPids(before).includes(runningPids(after)[0] ?? "");
  context.record.verify(CHECKS.returned, { isMet, observed: `engine ${describeEngines(before)}, ended with pkill; the section in the next 6 s:\n${seen.join("\n")}\nengine processes now: ${describeEngines(after)}\n${describe(back)}`, evidence: [...away, ...(await context.evidence.step("step4-engine-back", app))] });
  return isMet;
}

async function runSet31(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  const machine = { app, hypervisor: context.hypervisor };
  await openSettings(machine, 10_000);
  await chooseSection(machine, "Plugins", 10_000);
  const first = await waitFor("the plugin list", 15_000, async () => ((await readSection(app)).empty ? readSection(app) : undefined)).catch(() => readSection(app));
  const isEmpty = first.isButtonShown && first.empty === "No plugins installed." && first.rows === 0;
  context.record.verify(CHECKS.empty, { isMet: isEmpty, observed: describe(first), evidence: await context.evidence.step("step1-plugins-section", app) });
  const isCancelled = await stepCancel(context, app);
  const isRefused = await stepRefused(context, app);
  return (await stepEngine(context, app)) && isEmpty && isCancelled && isRefused;
}

export const PLUGINS_EMPTY_SCENARIOS: Scenario[] = [
  { id: "QA-SET-31", title: "Settings → Plugins with nothing installed: the list, Install from file…, and the engine ending", checks: Object.values(CHECKS), run: runSet31 },
];
