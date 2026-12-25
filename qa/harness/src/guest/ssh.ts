import { execFile, spawn, type ChildProcess } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";
import type { GuestConfig } from "../config.ts";

const run = promisify(execFile);

export class GuestCommandError extends Error {}

/** The longest any one guest command may run (A-48): past it the command is stopped and its check is BLOCKED, so it cannot hold vm.lock. */
const EXEC_BOUND_MS = 120_000;

/** Commands and file copies into the guest over SSH on the host-only forward (ADR-0014). */
export class Guest {
  private readonly config: GuestConfig;
  private readonly port: number;

  constructor(config: GuestConfig, port: number) {
    this.config = config;
    this.port = port;
  }

  async exec(command: string, boundMs = EXEC_BOUND_MS): Promise<string> {
    try {
      const { stdout } = await run("ssh", [...this.options("-p"), this.target(), command], { maxBuffer: 64 << 20, timeout: boundMs, killSignal: "SIGKILL" });
      return stdout;
    } catch (error) {
      const isStopped = (error as { killed?: boolean }).killed === true;
      if (isStopped) throw new GuestCommandError(`guest command still running after ${boundMs} ms, stopped: ${command}`);
      throw new GuestCommandError(`guest command failed: ${command}: ${(error as Error).message}`);
    }
  }

  async fetch(remotePath: string, localPath: string): Promise<void> {
    await run("scp", [...this.options("-P"), "-q", `${this.target()}:${remotePath}`, localPath]);
  }

  async push(localPath: string, remotePath: string): Promise<void> {
    await run("scp", [...this.options("-P"), "-q", localPath, `${this.target()}:${remotePath}`]);
  }

  /** Runs a long-lived command (tauri-driver) with a local port forwarded to the guest's loopback. */
  tunnel(command: string, forward: { local: number; remote: number }): ChildProcess {
    const args = [...this.options("-p", false), "-L", `127.0.0.1:${forward.local}:127.0.0.1:${forward.remote}`, this.target(), command];
    return spawn("ssh", args, { stdio: ["ignore", "pipe", "pipe"] });
  }

  private target(): string {
    return `${this.config.user}@127.0.0.1`;
  }

  /** Options for one ssh or scp call; `isShared` reuses the master connection (the tunnel keeps its own). */
  private options(portFlag: string, isShared = true): string[] {
    return [
      portFlag,
      String(this.port),
      "-i",
      this.config.keyPath,
      "-o",
      "StrictHostKeyChecking=no",
      "-o",
      "UserKnownHostsFile=/dev/null",
      "-o",
      "LogLevel=ERROR",
      "-o",
      "BatchMode=yes",
      ...(isShared ? this.sharedConnection() : []),
    ];
  }

  /** Reuse of one master connection (ControlMaster); it dies after 30 s without an answer, as in QA-NET-01's outage. */
  private sharedConnection(): string[] {
    const path = join(tmpdir(), `qa-ssh-${process.pid}-%p`);
    return ["-o", "ControlMaster=auto", "-o", `ControlPath=${path}`, "-o", "ControlPersist=120", "-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=6"];
  }
}
