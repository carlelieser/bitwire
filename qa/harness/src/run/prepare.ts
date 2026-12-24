import { readdir } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import type { HarnessConfig } from "../config.ts";
import type { Guest } from "../guest/ssh.ts";
import type { Hypervisor } from "../hypervisor/hypervisor.ts";
import { waitFor } from "./wait.ts";

const BOOT_BOUND_MS = 180_000;
const DESKTOP_BOUND_MS = 120_000;
/** The read-only engine reader the evidence uses (`guest/rpc.py`). */
const RPC_READER = join(dirname(fileURLToPath(import.meta.url)), "../../guest/rpc.py");

/**
 * Puts the guest in a known state for one scenario: snapshot reverted, booted on the host-only
 * network, the session's desktop up, and the build under test copied beside each other (ADR-0014).
 */
export async function prepareGuest(
  config: HarnessConfig,
  machine: { hypervisor: Hypervisor; guest: Guest },
  buildDir: string,
): Promise<void> {
  const { hypervisor, guest } = machine;
  await hypervisor.revert(config.vm.snapshot);
  await hypervisor.start();
  await waitFor("guest answers SSH", BOOT_BOUND_MS, () => guest.exec("true").catch(() => undefined));
  await waitFor("desktop session's Wayland socket exists", DESKTOP_BOUND_MS, () =>
    guest.exec("test -S /run/user/1000/wayland-0 && echo up").catch(() => undefined),
  );
  const appDir = config.guest.appPath.slice(0, config.guest.appPath.lastIndexOf("/"));
  await guest.exec(`mkdir -p ${appDir}`);
  for (const file of await readdir(buildDir)) {
    if (file !== "SHA256SUMS") await guest.push(join(buildDir, file), `${appDir}/${file}`);
  }
  await guest.push(RPC_READER, `${appDir}/rpc.py`);
  await guest.exec(`chmod +x ${appDir}/*`);
}
