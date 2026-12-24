import { appendFile, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { GuestAgent } from "../guest/agent.ts";
import { quote } from "../guest/files.ts";
import { Guest } from "../guest/ssh.ts";
import type { ScenarioContext } from "../run/context.ts";
import { Evidence } from "../run/evidence.ts";
import { prepareGuest } from "../run/prepare.ts";
import { Recorder } from "../run/recorder.ts";
import { AppHolder, type RunSetup, STOP_BOUND_MS } from "../run/runner.ts";
import { engineOf } from "../scenarios/steps/jobs.ts";
import { type Carry, checkingStart, runSession, SOAK_IDLE_EXIT, type SessionRecord } from "./session.ts";
import { renderSummary, type Tier } from "./summary.ts";

/** How often the soak empties the download folder of finished files so the guest's disk does not fill (soak.md §3). */
const HOUSEKEEPING_EVERY = 100;

/** A context over one VM for the whole soak: the guest is prepared once, not per session (scenarios/soak.md). */
export async function openSoakContext(setup: RunSetup, id: string): Promise<{ context: ScenarioContext; apps: AppHolder }> {
  const { config, hypervisor } = setup;
  const guest = new Guest(config.guest, config.vm.sshPort);
  await prepareGuest(config, { hypervisor, guest }, setup.buildDir);
  const apps = new AppHolder(config, guest);
  const context: ScenarioContext = {
    config,
    hypervisor,
    guest,
    agent: new GuestAgent(join(config.vm.dir, "qga.sock"), config.guest.user),
    fixtures: setup.fixtures,
    evidence: await Evidence.open(setup.runDir, id, hypervisor),
    record: new Recorder(),
    launchedApp: () => apps.current(),
    closeApp: () => apps.close().then(() => undefined),
  };
  const cli = config.guest.appPath.replace(/[^/]+$/, "bitwire");
  await guest.exec(`${cli} config set engine.idle_exit ${SOAK_IDLE_EXIT} && ${cli} config set checksum.sidecar_discovery true`);
  return { context, apps };
}

/** Deletes the files of completed jobs from the download folder; the jobs stay listed, as a person's history does. */
export async function emptyFinishedFiles(context: ScenarioContext): Promise<string> {
  const finished = (await engineOf(context).jobs()).filter((job) => job.state === "complete");
  const paths = finished.map((job) => quote(`${job.directory}/${job.name}`));
  for (let index = 0; index < paths.length; index += 200) {
    await context.guest.exec(`rm -f ${paths.slice(index, index + 200).join(" ")}`);
  }
  return `removed the files of ${finished.length} completed jobs`;
}

/** QA-SOAK-01: N sessions in a row on one VM; each session's record is appended to sessions.jsonl as it ends. */
export async function runShortSoak(setup: RunSetup, options: { sessions: number; tier: Tier }): Promise<string> {
  const { context, apps } = await openSoakContext(setup, "QA-SOAK-01");
  const log = join(context.evidence.dir, "sessions.jsonl");
  const records: SessionRecord[] = [];
  const carry: Carry = {};
  try {
    for (let number = 1; number <= options.sessions; number += 1) {
      const record = await runSession(context, number, carry).catch((error: Error) => brokenSession(number, error));
      records.push(record);
      await appendFile(log, `${JSON.stringify(record)}\n`);
      if (record.hang) await apps.close();
      if (number % HOUSEKEEPING_EVERY === 0) await context.evidence.note(`housekeeping-${number}.txt`, await emptyFinishedFiles(context));
      console.log(`session ${number}: ${record.workload} ${record.finding || record.laterFinding ? "NOT crash-free" : "crash-free"}${record.hang ? " (hang)" : ""}`);
    }
    await closeLastSession(context, records, carry);
  } finally {
    await apps.close().catch(() => undefined);
    const summary = renderSummary({ title: `QA-SOAK-01: ${records.length} short sessions`, tier: options.tier, note: SOAK_NOTE }, records);
    await writeFile(join(context.evidence.dir, "summary.md"), summary);
    await setup.hypervisor.stop(STOP_BOUND_MS);
  }
  return readFile(join(context.evidence.dir, "summary.md"), "utf8");
}

/** Records a session that broke outside its workload (the start, the checks) as a hang, with the reason. */
function brokenSession(number: number, error: Error): SessionRecord {
  return { number, workload: "—", quit: "quit", jobsStarted: 0, jobsCompleted: 0, hang: `session: ${error.message}`, crashRecords: [] };
}

/** The last session's next start, so its `interrupted` check is made too (scenarios/soak.md, check n.1). */
async function closeLastSession(context: ScenarioContext, records: SessionRecord[], carry: Carry): Promise<void> {
  const last = records.at(-1);
  if (!last) return;
  last.laterFinding = await checkingStart(context, carry).catch((error: Error) => {
    last.hang = [last.hang, `next start: ${error.message}`].filter(Boolean).join("\n");
    return last.laterFinding;
  });
}

const SOAK_NOTE = [
  "Fixture server only, on the host-only network: the public benchmark hosts are not yet in the repository (soak.md §3, Q-S2).",
  `\`engine.idle_exit\` is set to ${SOAK_IDLE_EXIT} for the soak; only arm64 builds are exercised.`,
].join(" ");
