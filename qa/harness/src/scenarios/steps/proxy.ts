import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import type { JobView } from "../../guest/engine.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";
import { addDialogText, clickDownload } from "../../app/screens.ts";
import { press } from "../../app/ui.ts";
import { describeCli, runCli, type CliResult } from "./cli.ts";
import { openAndType, waitForGone, waitForSteadyDialog } from "./dialogs.ts";
import { engineOf } from "./jobs.ts";

/** The servers the proxy scenarios run in the guest (`guest/proxies.py`), as root. */
const SCRIPT = join(dirname(fileURLToPath(import.meta.url)), "../../../guest/proxies.py");
const IN_GUEST = "/tmp/qa-proxies.py";
/** The fixture server, as the guest reaches it. */
export const FIXTURE_HOST = "10.0.2.100";
const FIXTURE_PORT = 8080;

export type Server = { kind: "http" | "socks" | "socks-refuse" | "web"; port: number; extra?: string };
export const logOf = (server: Server) => `/tmp/qa-${server.kind}-${server.port}.log`;
const pidOf = (server: Server) => `/tmp/qa-${server.kind}-${server.port}.pid`;

/** Copies the servers' script into the guest and counts, from here on, the connections the person's user opens to the fixture server itself. */
export async function prepareProxies(context: ScenarioContext): Promise<void> {
  await context.guest.push(SCRIPT, IN_GUEST);
  const rule = `meta skuid $(id -u) ip daddr ${FIXTURE_HOST} tcp dport ${FIXTURE_PORT} 'tcp flags & (syn | ack) == syn' counter`;
  await context.guest.exec(`sudo nft add table inet qa && sudo nft 'add chain inet qa out { type filter hook output priority 0 ; }' && sudo nft add rule inet qa out ${rule}`);
}

/** Starts one server as root, on the guest's loopback, and waits until it listens. */
export async function startServer(context: ScenarioContext, server: Server): Promise<void> {
  const line = `python3 ${IN_GUEST} ${server.kind} ${server.port} ${logOf(server)} ${server.extra ?? ""}`;
  await context.guest.exec(`sudo sh -c 'touch ${logOf(server)}; chmod 644 ${logOf(server)}; nohup ${line} > /dev/null 2>&1 & echo $! > ${pidOf(server)}'`);
  await waitFor(`port ${server.port} listening`, 10_000, async () => ((await context.guest.exec(`ss -ltn | grep -c ':${server.port} ' || true`)).trim() === "0" ? undefined : true));
}

/** Stops a server by the pid recorded when it started. */
export async function stopServer(context: ScenarioContext, server: Server): Promise<void> {
  await context.guest.exec(`sudo kill $(cat ${pidOf(server)})`);
}

/** The lines a server logged, oldest first. */
export async function logLines(context: ScenarioContext, server: Server): Promise<string[]> {
  return (await context.guest.exec(`cat ${logOf(server)} 2>/dev/null || true`)).split("\n").filter((line) => line !== "");
}

/** How many connections the person's user has opened straight to the fixture server since `prepareProxies`. */
export async function directConnections(context: ScenarioContext): Promise<number> {
  const listed = await context.guest.exec("sudo nft list chain inet qa out");
  const found = /counter packets (\d+)/.exec(listed);
  if (!found) throw new Error(`the guest's connection counter could not be read: ${listed}`);
  return Number(found[1]);
}

/** Sets settings through `bitwire config set`, in order; resolves every command's result. */
export async function configSet(context: ScenarioContext, pairs: [string, string][]): Promise<CliResult[]> {
  const results: CliResult[] = [];
  for (const [key, value] of pairs) results.push(await runCli(context, ["config", "set", key, value]));
  return results;
}

export const manualProxy = (type: string, port: number): [string, string][] => [
  ["proxy.manual.type", type],
  ["proxy.manual.host", "127.0.0.1"],
  ["proxy.manual.port", String(port)],
  ["proxy.mode", "manual"],
];

export const describeAll = (results: CliResult[]) => results.map(describeCli).join("\n");
export const describeJob = (job: JobView | undefined) => (job ? `state ${job.state}; ${job.completedBytes} of ${String(job.totalBytes ?? "?")} bytes; error: ${JSON.stringify(job.error ?? null)}` : "no job for the link");

/**
 * Adds a link through the app's add dialog (the CLI has no `add` yet): types it, waits for the row to settle, presses
 * Download. Resolves what the dialog said before the press, and whether it closed; a dialog left open is closed with Esc.
 */
export async function addLink(context: ScenarioContext, link: string): Promise<string> {
  await openAndType(context, [link], 30_000);
  const app = await context.launchedApp();
  await waitForSteadyDialog(app, 20_000).catch(() => undefined);
  const said = (await addDialogText(app)).replace(/\s+/g, " ").slice(0, 400);
  await clickDownload(app, 5_000).catch(() => undefined);
  const isClosed = await waitForGone(app.browser, "#add-inputs", 5_000).then(() => true, () => false);
  if (!isClosed) await press(context.hypervisor, ["esc"]);
  return `add dialog for ${link}: ${said}\nafter Download the dialog ${isClosed ? "closed" : "stayed open (closed with Esc)"}`;
}

/** Adds a link through the add dialog; resolves what the dialog said and the job, read once it is complete or after the bound. */
export async function addAndWait(context: ScenarioContext, link: string, boundMs: number): Promise<{ added: string; job: JobView | undefined }> {
  const added = await addLink(context, link);
  const read = async () => (await engineOf(context).jobs()).find((job) => job.input === link);
  const job = await waitFor(`the download of ${link} complete`, boundMs, async () => {
    const now = await read();
    return now?.state === "complete" ? now : undefined;
  }).catch(read);
  return { added, job };
}
