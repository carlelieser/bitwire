import { readFile } from "node:fs/promises";

export type Platform = "linux" | "windows" | "macos";

export type VmConfig = {
  platform: Platform;
  /** Folder holding disk.qcow2, vars.fd, and the QMP socket. */
  dir: string;
  /** Script that boots the guest: `<script> <dir> test <sshPort> <fixturePort>`. */
  startScript: string;
  snapshot: string;
  sshPort: number;
  webdriverPort: number;
  framebuffer: { width: number; height: number };
};

export type GuestConfig = {
  user: string;
  keyPath: string;
  /** The app binary inside the guest, as tauri-driver launches it. */
  appPath: string;
  /** The OS Downloads folder inside the guest. */
  downloadsDir: string;
};

export type HarnessConfig = {
  vm: VmConfig;
  guest: GuestConfig;
  fixturePort: number;
  /** Where run folders are written: `<runsDir>/<date>-<platform>-<sha>/`. */
  runsDir: string;
  mainCommit: string;
  /** Optional: a build of an earlier commit (the same files as `--build`), for scenarios that open a data folder an earlier version made. */
  olderBuildDir?: string;
};

export class ConfigError extends Error {}

/** Reads the harness config file; every field is required (A-48: config from a file, not the environment). */
export async function loadConfig(path: string): Promise<HarnessConfig> {
  const text = await readFile(path, "utf8").catch((error: Error) => {
    throw new ConfigError(`read harness config ${path}: ${error.message}`);
  });
  const config = JSON.parse(text) as HarnessConfig;
  for (const key of ["vm", "guest", "fixturePort", "runsDir", "mainCommit"] as const) {
    if (config[key] === undefined) throw new ConfigError(`harness config ${path}: missing ${key}`);
  }
  return config;
}
