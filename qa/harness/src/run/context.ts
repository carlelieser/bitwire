import type { HarnessConfig } from "../config.ts";
import type { AppSession } from "../app/session.ts";
import type { FixtureServer } from "../fixtures/server.ts";
import type { GuestAgent } from "../guest/agent.ts";
import type { Guest } from "../guest/ssh.ts";
import type { Hypervisor } from "../hypervisor/hypervisor.ts";
import type { Evidence } from "./evidence.ts";
import type { CheckSpec, Recorder } from "./recorder.ts";

/** The address the guest reaches the fixture server at, through QEMU's guestfwd (start.sh). */
export const FIXTURE_ORIGIN = "http://10.0.2.100:8080";

/** Everything one scenario run can use. The guest is booted from its snapshot with the build installed. */
export type ScenarioContext = {
  config: HarnessConfig;
  hypervisor: Hypervisor;
  guest: Guest;
  /** Commands in the guest over virtio-serial: the channel left while the network link is down. */
  agent: GuestAgent;
  fixtures: FixtureServer;
  evidence: Evidence;
  record: Recorder;
  /** The app under WebDriver, launched on first use. */
  launchedApp(): Promise<AppSession>;
  /** Ends the current app session, if any; the next `launchedApp` starts the app again (restart scenarios). */
  closeApp(): Promise<void>;
};

export type Scenario = {
  id: string;
  title: string;
  /** Every check the scenario can record, so a failed step blocks the rest by name. */
  checks: CheckSpec[];
  /** True for a scenario about the welcome flow: its launches leave the flow as the app shows it. Every other scenario's launch leaves the flow by **Skip setup**. */
  isAboutWelcome?: boolean;
  /** Runs the steps; returns whether the scenario's goal was reached. */
  run(context: ScenarioContext): Promise<boolean>;
};
