import { mkdir, readdir, readFile, rm, stat, statfs, writeFile } from "node:fs/promises";
import { basename, dirname, join } from "node:path";
import { waitFor } from "./wait.ts";

/** A-51: the host keeps this much disk free with every guest's image present. */
export const DISK_FLOOR_BYTES = 40 * 1024 ** 3;

const LOCK_POLL_MS = 100;

/**
 * The QA guests on this host (A-99): each running guest leaves a marker named after its VM folder in `vm-run/`,
 * and a run that must be alone (gate, timing, a build in a guest) holds `vm.lock`, made with mkdir.
 */
export class SharedGuests {
  private readonly sharedDir: string;
  private readonly name: string;
  private readonly markers: string;
  private readonly lock: string;
  private readonly seen = new Set<string>();

  constructor(sharedDir: string, name: string) {
    this.sharedDir = sharedDir;
    this.name = name;
    this.markers = join(sharedDir, "vm-run");
    this.lock = join(sharedDir, "vm.lock");
  }

  /** The guests' shared folder is the one that holds `vms/`, beside each VM folder. */
  static forVm(vmDir: string): SharedGuests {
    return new SharedGuests(dirname(dirname(vmDir)), basename(vmDir));
  }

  /** Starts a run beside the other guest: refused while the other holds `vm.lock` or below the disk floor. */
  async enter(runDir: string): Promise<void> {
    if (await this.isLockHeld()) throw new Error(`preflight: ${this.lock} is held by a run that must be alone`);
    await this.checkDisk();
    await this.writeMarker(runDir);
  }

  /** Starts a run that must be alone: waits, within the bound, to take `vm.lock`, then for the other guest's run to end. */
  async enterAlone(runDir: string, boundMs: number): Promise<void> {
    const isTaken = async () => mkdir(this.lock).then(() => true, () => undefined);
    await waitFor(`${this.lock} to be free`, boundMs, async () => (await isTaken()) ?? (await pause(LOCK_POLL_MS), undefined));
    await writeFile(join(this.lock, "owner"), `${this.name} ${process.pid} ${runDir}\n`);
    await waitFor("the other guest's run to end", boundMs, async () => ((await this.others()).length === 0 ? true : undefined));
    await this.writeMarker(runDir);
  }

  /** Notes which other guests are running now; call at the start and after each scenario. */
  async observe(): Promise<void> {
    for (const other of await this.others()) this.seen.add(other);
  }

  /** The report line (A-99): the guests that ran beside this run, or "alone". */
  beside(): string {
    return this.seen.size === 0 ? "alone" : [...this.seen].sort().join(", ");
  }

  /** Ends the run: removes the marker, and `vm.lock` when this run held it. */
  async leave(isAlone: boolean): Promise<void> {
    await rm(join(this.markers, this.name), { force: true });
    if (isAlone) await rm(this.lock, { recursive: true, force: true });
  }

  /** Other guests' markers whose run is still alive; a run that died leaves a marker naming a pid that is gone. */
  private async others(): Promise<string[]> {
    const names = await readdir(this.markers).catch(() => [] as string[]);
    const alive: string[] = [];
    for (const entry of names.filter((name) => name !== this.name)) {
      const pid = Number((await readFile(join(this.markers, entry), "utf8")).split(" ")[0]);
      if (isRunning(pid)) alive.push(entry);
    }
    return alive;
  }

  private async isLockHeld(): Promise<boolean> {
    return stat(this.lock).then(
      () => true,
      (error: NodeJS.ErrnoException) => error.code !== "ENOENT",
    );
  }

  private async checkDisk(): Promise<void> {
    const stats = await statfs(this.sharedDir);
    const free = stats.bavail * stats.bsize;
    if (free < DISK_FLOOR_BYTES) throw new Error(`preflight: ${Math.floor(free / 1024 ** 3)} GB free, below the 40 GB floor (A-51)`);
  }

  private async writeMarker(runDir: string): Promise<void> {
    await mkdir(this.markers, { recursive: true });
    await writeFile(join(this.markers, this.name), `${process.pid} ${runDir}\n`);
  }
}

/** Whether a process with this pid exists (signal 0 tests without sending anything). */
function isRunning(pid: number): boolean {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === "EPERM";
  }
}

function pause(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
