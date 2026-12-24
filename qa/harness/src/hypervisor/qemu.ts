import { spawn, execFile } from "node:child_process";
import { promisify } from "node:util";
import { copyFile } from "node:fs/promises";
import { join } from "node:path";
import type { VmConfig } from "../config.ts";
import { waitFor } from "../run/wait.ts";
import type { Hypervisor, KeyName, MouseButton, Point } from "./hypervisor.ts";
import type { LoadGate } from "./load.ts";
import { QmpClient } from "./qmp.ts";

const run = promisify(execFile);
const POINTER_RANGE = 32767;
/** How long a guest start waits for the host's CPU and memory to allow it (A-112) before the run fails. */
const STOP_BOUND_ON_OVERLOAD_MS = 60_000;
const START_HOLD_MS = 2 * 60 * 60_000;

/** QEMU on HVF (ADR-0014): snapshots in the qcow2, input and screenshots over QMP. */
export class QemuHypervisor implements Hypervisor {
  private readonly vm: VmConfig;
  private readonly fixturePort: number;
  private readonly load: LoadGate;
  private qmp: QmpClient | undefined;
  private pid: number | undefined;
  private endWatch: (() => void) | undefined;

  constructor(vm: VmConfig, fixturePort: number, load: LoadGate) {
    this.vm = vm;
    this.fixturePort = fixturePort;
    this.load = load;
  }

  /** Reverts the disk to the snapshot and the firmware variables to the copy taken with it (`vars.<snapshot>.fd`). */
  async revert(snapshot: string): Promise<void> {
    await run("qemu-img", ["snapshot", "-a", snapshot, join(this.vm.dir, "disk.qcow2")]);
    await copyFile(join(this.vm.dir, `vars.${snapshot}.fd`), join(this.vm.dir, "vars.fd"));
  }

  /** Starts the guest once the host's CPU and memory allow it (A-112); `start.sh` gives it 4 vCPUs and 8 GB. */
  async start(): Promise<void> {
    await this.load.beforeStart(START_HOLD_MS);
    const args = [this.vm.dir, "test", String(this.vm.sshPort), String(this.fixturePort)];
    const child = spawn(this.vm.startScript, args, { detached: true, stdio: "ignore" });
    child.unref();
    this.pid = child.pid;
    const socket = join(this.vm.dir, "qmp.sock");
    this.qmp = await waitFor("QMP socket accepts", 30_000, () => QmpClient.connect(socket).catch(() => undefined));
    this.endWatch = this.load.watch(() => this.stop(STOP_BOUND_ON_OVERLOAD_MS));
  }

  async stop(boundMs: number): Promise<void> {
    const pid = this.pid;
    if (pid === undefined) return;
    this.endWatch?.();
    this.endWatch = undefined;
    await this.client().execute("system_powerdown");
    const isOff = await waitFor("guest powered off", boundMs, async () => (isRunning(pid) ? undefined : true)).catch(() => false);
    if (!isOff) {
      // The guest ignored the power button past the bound (seen once at the end of a long soak); the snapshot is
      // reverted before the next run, so ending QEMU loses nothing that a run keeps.
      console.warn(`guest did not power off within ${boundMs} ms; ending QEMU`);
      await this.client().execute("quit").catch(() => undefined);
      await waitFor("QEMU ended", 10_000, async () => (isRunning(pid) ? undefined : true));
    }
    this.qmp?.close();
    this.qmp = undefined;
    this.pid = undefined;
    await this.load.afterStop();
  }

  async capture(path: string): Promise<void> {
    await this.client().execute("screendump", { filename: path, format: "png" });
  }

  async keys(chord: KeyName[]): Promise<void> {
    const key = (name: KeyName, isDown: boolean) => ({
      type: "key",
      data: { down: isDown, key: { type: "qcode", data: name } },
    });
    const down = chord.map((name) => key(name, true));
    const up = [...chord].reverse().map((name) => key(name, false));
    await this.client().execute("input-send-event", { events: [...down, ...up] });
  }

  async click(point: Point, which: MouseButton = "left"): Promise<void> {
    const { width, height } = this.vm.framebuffer;
    const axis = (name: string, value: number, size: number) => ({
      type: "abs",
      data: { axis: name, value: Math.round((value / size) * POINTER_RANGE) },
    });
    const button = (isDown: boolean) => ({ type: "btn", data: { down: isDown, button: which } });
    const move = [axis("x", point.x, width), axis("y", point.y, height)];
    await this.client().execute("input-send-event", { events: move });
    await this.client().execute("input-send-event", { events: [button(true)] });
    await this.client().execute("input-send-event", { events: [button(false)] });
  }

  async setLink(isUp: boolean): Promise<void> {
    await this.client().execute("set_link", { name: "n0", up: isUp });
  }

  private client(): QmpClient {
    if (!this.qmp) throw new Error(`QEMU guest ${this.vm.dir} is not running`);
    return this.qmp;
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
