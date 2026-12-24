import type { EngineReader } from "../guest/engine.ts";
import type { Guest } from "../guest/ssh.ts";
import { waitFor } from "../run/wait.ts";

/** The two Bitwire processes a session watches (qa/soak.md §2). */
export type Pids = { ui: string; engine: string };

export async function readPids(guest: Guest): Promise<Pids> {
  const first = async (name: string) => (await guest.exec(`pgrep -x ${name} | head -1 || true`)).trim();
  return { ui: await first("bitwire-desktop"), engine: await first("bitwired") };
}

export async function isAlive(guest: Guest, pid: string): Promise<boolean> {
  if (!pid) return false;
  return (await guest.exec(`kill -0 ${pid} 2>/dev/null && echo up || echo gone`)).trim() === "up";
}

/** Waits until every pid has exited; returns false when one is still there at the bound. */
export async function waitForExit(guest: Guest, pids: string[], boundMs: number): Promise<boolean> {
  const isGone = async () => {
    for (const pid of pids) if (await isAlive(guest, pid)) return undefined;
    return true;
  };
  return waitFor(`pids ${pids.join(", ")} exited`, boundMs, isGone).catch(() => false);
}

/**
 * The OS's crash records naming a Bitwire binary since a time (Linux: systemd-coredump and apport). Kept as
 * evidence beside the process findings; a record with no matching finding is reported as UNCLEAR (soak.md §2).
 */
export async function crashRecordsSince(guest: Guest, sinceSeconds: number): Promise<string[]> {
  const coredumps = await guest.exec(`coredumpctl list --no-pager --no-legend --since=@${sinceSeconds} 2>/dev/null || true`);
  const apport = await guest.exec(`find /var/crash -newermt @${sinceSeconds} -name '*bitwire*' 2>/dev/null || true`);
  return [...coredumps.split("\n"), ...apport.split("\n")].filter((line) => /bitwire/i.test(line));
}

/**
 * `interrupted` entries logged since a time: the engine logs one at start for a job whose newest entry is not
 * `stopped`, "which only a crash leaves" (ARCHITECTURE, Job log). Read for jobs not complete and for the previous
 * session's own jobs (by their session-unique input), which a requeue may already have completed.
 */
export async function interruptedSince(engine: EngineReader, since: { seconds: number; marker: string }): Promise<string[]> {
  const jobs = (await engine.jobs()).filter((job) => job.state !== "complete" || job.input.endsWith(since.marker));
  const found: string[] = [];
  for (const job of jobs) {
    const log = ((await engine.job(job.id, ["log"])).log as { entries?: { at: number; kind: string }[] } | undefined)?.entries ?? [];
    if (log.some((entry) => entry.kind === "interrupted" && entry.at >= since.seconds)) found.push(`${job.id} ${job.name}`);
  }
  return found;
}

/** The guest's clock in whole seconds, the clock the engine's log entries use. */
export async function guestSeconds(guest: Guest): Promise<number> {
  return Number((await guest.exec("date +%s")).trim());
}

/** One long-session sample (QA-SOAK-02 step 2): pids, resident memory in KiB, the engine's open files. */
export async function sampleProcesses(guest: Guest, pids: Pids) {
  const rss = async (pid: string) => Number((await guest.exec(`ps -o rss= -p ${pid} 2>/dev/null || echo 0`)).trim() || 0);
  const files = Number((await guest.exec(`ls /proc/${pids.engine}/fd 2>/dev/null | wc -l`)).trim() || 0);
  return { uiRssKiB: await rss(pids.ui), engineRssKiB: await rss(pids.engine), engineOpenFiles: files };
}
