import { join } from "node:path";
import { GuestAgent } from "../guest/agent.ts";
import type { HarnessConfig } from "../config.ts";
import { AppSession } from "../app/session.ts";
import type { FixtureServer } from "../fixtures/server.ts";
import { Guest } from "../guest/ssh.ts";
import { collectGuestState } from "../guest/collect.ts";
import type { Hypervisor } from "../hypervisor/hypervisor.ts";
import type { Scenario } from "./context.ts";
import { Evidence } from "./evidence.ts";
import { prepareGuest } from "./prepare.ts";
import { Recorder } from "./recorder.ts";
import { skipWelcome } from "../app/welcome.ts";
import type { ScenarioResult } from "./result.ts";

export const STOP_BOUND_MS = 120_000;

export type RunSetup = {
  config: HarnessConfig;
  hypervisor: Hypervisor;
  fixtures: FixtureServer;
  runDir: string;
  buildDir: string;
};

/** Runs one scenario from a fresh snapshot; a failed step blocks the checks after it, never retried (criteria §3). */
export async function runScenario(setup: RunSetup, scenario: Scenario): Promise<ScenarioResult> {
  const { config, hypervisor } = setup;
  const guest = new Guest(config.guest, config.vm.sshPort);
  const evidence = await Evidence.open(setup.runDir, scenario.id, hypervisor);
  const record = new Recorder();
  setup.fixtures.reset();
  const apps = new AppHolder(config, guest, scenario.isAboutWelcome === true);
  const result: ScenarioResult = { id: scenario.id, title: scenario.title, checks: record.checks, isGoalReached: false };
  try {
    await prepareGuest(config, { hypervisor, guest }, setup.buildDir);
  } catch (error) {
    result.environmentFault = `guest preparation failed: ${(error as Error).message}`;
    record.blockRemaining(scenario.checks, result.environmentFault);
    await hypervisor.stop(STOP_BOUND_MS).catch(() => undefined);
    return result;
  }
  try {
    const context = {
      config,
      hypervisor,
      guest,
      agent: new GuestAgent(join(config.vm.dir, "qga.sock"), config.guest.user),
      fixtures: setup.fixtures,
      evidence,
      record,
      launchedApp: () => apps.current(),
      closeApp: () => apps.close().then(() => undefined),
    };
    result.isGoalReached = await scenario.run(context);
  } catch (error) {
    const reason = `step failed: ${(error as Error).message}`;
    await evidence.step("failure").catch(() => undefined);
    record.blockRemaining(scenario.checks, reason);
    await evidence.note("failure.txt", `${reason}\n${(error as Error).stack ?? ""}`);
  }
  await finish({ setup, guest, evidence, apps });
  if (apps.welcomeSkips > 0) result.welcomeSkips = apps.welcomeSkips;
  if (apps.undecidedLaunches > 0) result.undecidedLaunches = apps.undecidedLaunches;
  return result;
}

/**
 * Saves the scenario's evidence and stops the VM whatever state the scenario left: the link is put back up first
 * (a scenario that failed during an outage leaves it down), and each teardown step's outcome goes to teardown.txt.
 */
async function finish(parts: { setup: RunSetup; guest: Guest; evidence: Evidence; apps: AppHolder }) {
  const requests = parts.setup.fixtures.records.map((entry) => JSON.stringify(entry)).join("\n");
  await parts.evidence.note("fixture-requests.jsonl", `${requests}\n`);
  const outcome = (step: Promise<unknown>) => step.then((value) => String(value ?? "done"), (error: Error) => `failed: ${error.message}`);
  const lines = [
    `link up: ${await outcome(parts.setup.hypervisor.setLink(true))}`,
    `closing the app: ${await outcome(parts.apps.close())}`,
    `guest state: ${await outcome(collectGuestState(parts.guest, parts.evidence.dir))}`,
  ];
  await parts.evidence.note("teardown.txt", `${lines.join("\n")}\n`);
  await parts.setup.hypervisor.stop(STOP_BOUND_MS);
}

/** Holds the scenario's one app session at a time. */
export class AppHolder {
  /** How many of this scenario's launches showed the welcome flow and left it by **Skip setup**. */
  welcomeSkips = 0;
  /** How many of its launches showed neither the flow, the main window nor Start failed within the bound. */
  undecidedLaunches = 0;
  private session: AppSession | undefined;
  private readonly config: HarnessConfig;
  private readonly guest: Guest;
  private readonly isAboutWelcome: boolean;

  constructor(config: HarnessConfig, guest: Guest, isAboutWelcome = false) {
    this.config = config;
    this.guest = guest;
    this.isAboutWelcome = isAboutWelcome;
  }

  /** The app's session, launched when there is none; a launch that shows the welcome flow leaves it, unless the scenario keeps it. */
  async current(): Promise<AppSession> {
    if (this.session) return this.session;
    const session = await AppSession.launch(this.config, this.guest);
    this.session = session;
    if (this.isAboutWelcome) return session;
    const outcome = await skipWelcome(session);
    if (outcome === "skipped") this.welcomeSkips += 1;
    if (outcome === "undecided") this.undecidedLaunches += 1;
    return session;
  }

  async close(): Promise<string> {
    const session = this.session;
    this.session = undefined;
    return session ? session.close() : "no app session";
  }
}
