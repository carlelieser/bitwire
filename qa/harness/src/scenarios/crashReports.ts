import { waitForMainWindow } from "../app/screens.ts";
import { openSettings, sectionList } from "../app/settings.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { describeCli, runCli } from "./steps/cli.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { engineOf, waitForState } from "./steps/jobs.ts";

const F73 = "FEATURES §F-7.3";
const OPT_IN = `${F73}: "**Crash reports** are an opt-in, off by default (\`telemetry.crash_reports\`)."`;
const SAVED = `${F73}: "With it on, a crash of the engine or of the desktop app once it has reached the engine, or an error one of them caught, saves a report in the data folder's \`crashes\` folder, the newest 10 kept and older ones removed the next time Bitwire starts"`;
const HOLDS = `${F73}: "holding Bitwire's version, the system, and where in Bitwire it failed, and never a message, a path, a link, a file name, or anything about a download"`;
const HOW = `${F73}: "for now the setting is turned on only with \`bitwire config set telemetry.crash_reports true\`"`;
const NOT_SENT = `${F73}: "Nothing is sent anywhere."`;
const PANICS = "ARCHITECTURE §12.2: `bitwired`, the desktop shell, and the CLI each install the panic hook of `bw-crash`; #245, as Engineering gave it: only panics are caught, and there is no built-in way to force one yet";

const FOLDER = "~/.local/share/bitwire/crashes";
const KEY = "telemetry.crash_reports";
/** What no report may hold: the home folder, the download's name and link, and the fixture server's address. */
const PRIVATE = ["/home/", "small.bin", "10.0.2.100", "http://", "https://"];

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });
const CRH4 = {
  off: spec("1.1", [OPT_IN], `on a new data folder ${KEY} reads false and the crashes folder holds no report`, "S2"),
  none: spec("2.1", [OPT_IN], "with the setting off, the engine ended by SIGABRT leaves no report", "S1"),
  on: spec("3.1", [HOW, OPT_IN], `\`bitwire config set ${KEY} true\` exits 0 and prints true, and the engine's settings then read true`, "S2"),
  holds: spec("4.1", [SAVED, HOLDS, PANICS], "with the setting on, after the engine is ended by SIGABRT and the app by SIGSEGV: at most 10 reports, and no report holds the home folder, the download's name, its link or the server's address. How many reports the two signals left is recorded, not judged", "S1"),
  stops: spec("5.1", [OPT_IN], "with the setting turned off again, the engine ended by SIGABRT adds no report", "S2"),
  quiet: spec("6.1", [NOT_SENT], "from the first step to the last, the person's user opened no connection to anything but this machine and the fixture server", "S1"),
};

/** `names` are the reports (`.json`); `others` is whatever else the folder holds, such as a run's lock file. */
type Reports = { names: string[]; others: string[]; text: string };

async function reports(context: ScenarioContext): Promise<Reports> {
  const all = (await context.guest.exec(`ls -A ${FOLDER} 2>/dev/null || true`)).split("\n").filter((name) => name !== "");
  const names = all.filter((name) => name.endsWith(".json"));
  const text = names.length > 0 ? await context.guest.exec(`cd ${FOLDER} && for f in *.json; do echo "== $f"; cat "$f"; echo; done`) : "";
  return { names, others: all.filter((name) => !name.endsWith(".json")), text };
}
const told = (now: Reports) => `reports in the crashes folder: ${now.names.length > 0 ? now.names.join(", ") : "none"}; other files there: ${now.others.join(", ") || "none"}`;

/** Ends a running process by a signal and waits 5 s; resolves the pid it had, or says that none ran. */
async function end(context: ScenarioContext, process: string, signal: "ABRT" | "SEGV"): Promise<string> {
  // An engine that ended can stay listed as a dead process (issue #443); only a live one is ended.
  const pid = (await context.guest.exec(`ps -C ${process} -o pid=,stat= | awk '$2 !~ /Z/ {print $1}' | head -1 || true`)).trim();
  if (pid === "") return `no ${process} was running`;
  await context.guest.exec(`kill -${signal} ${pid}`);
  await new Promise((resolve) => setTimeout(resolve, 5_000));
  return `${process} pid ${pid} ended by SIG${signal}`;
}

/** Counts, from here on, new connections the person's user opens to anything but this machine and the fixture server. */
async function countOutbound(context: ScenarioContext): Promise<void> {
  const rule = "meta skuid $(id -u) ip daddr != { 127.0.0.0/8, 10.0.2.100 } ct state new counter";
  await context.guest.exec(`sudo nft add table inet qa && sudo nft 'add chain inet qa out { type filter hook output priority 0 ; }' && sudo nft add rule inet qa out ${rule}`);
}
async function outbound(context: ScenarioContext): Promise<string> {
  return /counter packets \d+/.exec(await context.guest.exec("sudo nft list chain inet qa out"))?.[0] ?? "counter not readable";
}

/** Steps 1 and 2: the default, and a signal with the setting off. */
async function stepsOff(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  const got = await runCli(context, ["config", "get", KEY]);
  const first = await reports(context);
  const main = await openSettings({ app, hypervisor: context.hypervisor }, 10_000);
  const sections = (await sectionList(app)).map((section) => section.label).join(", ");
  await app.browser.closeWindow();
  await app.browser.switchToWindow(main);
  const isOff = got.stdout.trim() === "false" && first.names.length === 0;
  context.record.verify(CRH4.off, { isMet: isOff, observed: `${describeCli(got)}\n${told(first)}\nSettings sections (recorded): ${sections}`, evidence: [] });
  await addThroughDialog(context, [fixtureUrl("FX-SMALL")], "step2");
  await waitForState(context, "small.bin", "complete", 30_000);
  const ended = await end(context, "bitwired", "ABRT");
  const after = await reports(context);
  const isNone = ended.includes("ended by") && after.names.length === 0;
  context.record.verify(CRH4.none, { isMet: isNone, observed: `${ended}\n${told(after)}`, evidence: await context.evidence.step("step2-off", app) });
  return isOff && isNone;
}

/** Steps 3 and 4: the setting on, then both processes ended by a signal. */
async function stepsOn(context: ScenarioContext): Promise<boolean> {
  const set = await runCli(context, ["config", "set", KEY, "true"]);
  const stored = (await engineOf(context).settings())[KEY];
  const isOn = set.code === 0 && set.stdout.trim() === "true" && stored === true;
  context.record.verify(CRH4.on, { isMet: isOn, observed: `${describeCli(set)}\nsettings.get ${KEY}: ${String(stored)}`, evidence: [] });
  const ended = [await end(context, "bitwired", "ABRT"), await end(context, "bitwire-desktop", "SEGV")];
  const now = await reports(context);
  const found = PRIVATE.filter((word) => now.text.includes(word));
  const isClean = now.names.length <= 10 && found.length === 0;
  const count = now.names.length === 0 ? "the two signals left no report, so no report's text could be read" : `${now.names.length} report(s); private words found: ${found.join(", ") || "none"}`;
  context.record.verify(CRH4.holds, { isMet: isClean, observed: `${ended.join("\n")}\n${told(now)}\n${count}`, evidence: now.text === "" ? [] : [await context.evidence.note("reports.txt", now.text)] });
  return isOn && isClean;
}

async function runCrh04(context: ScenarioContext): Promise<boolean> {
  await countOutbound(context);
  const isOffMet = await stepsOff(context);
  const isOnMet = await stepsOn(context);
  await context.closeApp().catch(() => undefined);
  const before = await reports(context);
  const set = await runCli(context, ["config", "set", KEY, "false"]);
  const ended = await end(context, "bitwired", "ABRT");
  const after = await reports(context);
  const isStopped = set.code === 0 && set.stdout.trim() === "false" && after.names.length === before.names.length;
  context.record.verify(CRH4.stops, { isMet: isStopped, observed: `${describeCli(set)}\n${ended}\nbefore: ${told(before)}\nafter: ${told(after)}`, evidence: [] });
  const counted = await outbound(context);
  context.record.verify(CRH4.quiet, { isMet: counted === "counter packets 0", observed: `new connections to anything but this machine and the fixture server: ${counted}`, evidence: [] });
  return isOffMet && isOnMet && isStopped && counted === "counter packets 0";
}

export const CRASH_REPORT_SCENARIOS: Scenario[] = [
  { id: "QA-CRH-04", title: "Crash reports: off by default, turned on from the CLI, and what a process ended by a signal leaves", checks: Object.values(CRH4), run: runCrh04 },
];
