import { execFile, spawn } from "node:child_process";
import { readFile, writeFile } from "node:fs/promises";
import type { Server } from "node:net";
import { join } from "node:path";
import { promisify } from "node:util";
import type { VmConfig } from "../config.ts";
import { waitFor } from "../run/wait.ts";
import { forwardPort } from "./forward.ts";
import type { Hypervisor, KeyName, MouseButton, Point } from "./hypervisor.ts";
import { keysymFor } from "./keysyms.ts";
import type { LoadGate } from "./load.ts";
import { encodePng } from "./png.ts";
import { RfbClient } from "./rfb.ts";

const run = promisify(execFile);
const RUN_NAME = "bitwire-macos-run";
const START_HOLD_MS = 2 * 60 * 60_000;
const STOP_BOUND_ON_OVERLOAD_MS = 60_000;
const BUTTON_MASK: Record<MouseButton, number> = { left: 1, right: 4 };
const VNC_URL = /vnc:\/\/:([^@\s]+)@([\d.]+):(\d+)/;

/**
 * tart on Virtualization.framework (ADR-0014, A-51): each run is a copy-on-write clone of the base guest, and the
 * screen, keys and pointer go over the hypervisor's own VNC server, so no window opens on the host.
 */
export class TartHypervisor implements Hypervisor {
  private readonly vm: VmConfig;
  private readonly load: LoadGate;
  private readonly env: NodeJS.ProcessEnv;
  private rfb: RfbClient | undefined;
  private ssh: Server | undefined;
  private pid: number | undefined;
  private endWatch: (() => void) | undefined;

  constructor(vm: VmConfig, load: LoadGate) {
    this.vm = vm;
    this.load = load;
    this.env = { ...process.env, TART_HOME: join(vm.dir, "tart") };
  }

  /** Replaces the run guest with a fresh clone of the base guest the snapshot names. */
  async revert(snapshot: string): Promise<void> {
    await this.tart(["delete", RUN_NAME]).catch(() => undefined);
    await this.tart(["clone", snapshot, RUN_NAME]);
  }

  /** Starts the run guest once the host's CPU and memory allow it (A-112), and forwards its SSH to the config's port. */
  async start(): Promise<void> {
    await this.load.beforeStart(START_HOLD_MS);
    await writeFile(join(this.vm.dir, "run.log"), "");
    const child = spawn(this.vm.startScript, [this.vm.dir, "test", RUN_NAME], { detached: true, stdio: "ignore" });
    child.unref();
    this.pid = child.pid;
    await writeFile(join(this.vm.dir, "run.pid"), `${child.pid}\n`);
    const address = await waitFor("tart prints its VNC address", 60_000, () => this.vncAddress());
    this.rfb = await waitFor("VNC server accepts", 30_000, () => RfbClient.connect(address).catch(() => undefined));
    const host = await waitFor("guest has an address", 180_000, () => this.tart(["ip", RUN_NAME]).then((ip) => ip.trim() || undefined, () => undefined));
    this.ssh = await forwardPort(this.vm.sshPort, { host, port: 22 });
    this.endWatch = this.load.watch(() => this.stop(STOP_BOUND_ON_OVERLOAD_MS));
  }

  async stop(boundMs: number): Promise<void> {
    const pid = this.pid;
    if (pid === undefined) return;
    this.endWatch?.();
    this.endWatch = undefined;
    this.rfb?.close();
    this.rfb = undefined;
    this.ssh?.close();
    this.ssh = undefined;
    await this.tart(["stop", RUN_NAME, "--timeout", String(Math.ceil(boundMs / 1000))]).catch(() => undefined);
    const isOff = await waitFor("guest ended", 15_000, async () => (isRunning(pid) ? undefined : true)).catch(() => false);
    if (!isOff) process.kill(pid);
    this.pid = undefined;
    await this.load.afterStop();
  }

  async capture(path: string): Promise<void> {
    // A connection of its own for each picture: one try at a second frame on a connection got no answer (cause unknown).
    const address = await this.vncAddress();
    if (!address) throw new Error("tart guest: no VNC address in run.log");
    const camera = await RfbClient.connect(address);
    try {
      const frame = await camera.frame();
      await writeFile(path, encodePng(frame, frame.rgb));
    } finally {
      camera.close();
    }
  }

  async keys(chord: KeyName[]): Promise<void> {
    const client = this.client();
    for (const key of chord) client.key(keysymFor(key), true);
    for (const key of [...chord].reverse()) client.key(keysymFor(key), false);
  }

  async click(point: Point, which: MouseButton = "left"): Promise<void> {
    const client = this.client();
    client.pointer(point, 0);
    client.pointer(point, BUTTON_MASK[which]);
    client.pointer(point, 0);
  }

  /** Not built for tart yet: scenarios that take the network away do not run on macOS. */
  async setLink(isUp: boolean): Promise<void> {
    if (!isUp) throw new Error("tart guest: taking the network link down is not built yet");
  }

  private async vncAddress() {
    const match = VNC_URL.exec(await readFile(join(this.vm.dir, "run.log"), "utf8"));
    return match ? { password: decodeURIComponent(match[1] ?? ""), host: match[2] ?? "", port: Number(match[3]), pixelBytes: 8 as const } : undefined;
  }

  private async tart(args: string[]): Promise<string> {
    return (await run("tart", args, { env: this.env })).stdout;
  }

  private client(): RfbClient {
    if (!this.rfb) throw new Error(`tart guest ${RUN_NAME} is not running`);
    return this.rfb;
  }
}

function isRunning(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}
