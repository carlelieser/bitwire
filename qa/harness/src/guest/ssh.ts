import { execFile, spawn, type ChildProcess } from "node:child_process";
import { promisify } from "node:util";
import type { GuestConfig } from "../config.ts";

const run = promisify(execFile);

export class GuestCommandError extends Error {}

/** Commands and file copies into the guest over SSH on the host-only forward (ADR-0014). */
export class Guest {
  private readonly config: GuestConfig;
  private readonly port: number;

  constructor(config: GuestConfig, port: number) {
    this.config = config;
    this.port = port;
  }

  async exec(command: string): Promise<string> {
    try {
      const { stdout } = await run("ssh", [...this.options("-p"), this.target(), command], { maxBuffer: 64 << 20 });
      return stdout;
    } catch (error) {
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
    const args = [...this.options("-p"), "-L", `127.0.0.1:${forward.local}:127.0.0.1:${forward.remote}`, this.target(), command];
    return spawn("ssh", args, { stdio: ["ignore", "pipe", "pipe"] });
  }

  private target(): string {
    return `${this.config.user}@127.0.0.1`;
  }

  private options(portFlag: string): string[] {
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
    ];
  }
}
