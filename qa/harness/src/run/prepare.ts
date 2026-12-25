import { readdir } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import type { HarnessConfig } from "../config.ts";
import type { Guest } from "../guest/ssh.ts";
import type { Hypervisor } from "../hypervisor/hypervisor.ts";
import { waitFor } from "./wait.ts";

const BOOT_BOUND_MS = 180_000;
const DESKTOP_BOUND_MS = 120_000;
/**
 * No screen blanking or lock in the session: a lock takes the window's focus after 5 idle minutes (GNOME's default),
 * which a long run reaches. Set each run, as images made before the recipe's dconf defaults still blank.
 */
const DESKTOP_AWAKE = [
  "export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus",
  "gsettings set org.gnome.desktop.session idle-delay 0",
  "gsettings set org.gnome.desktop.screensaver lock-enabled false",
  "gsettings set org.gnome.desktop.screensaver idle-activation-enabled false",
].join(" && ");
/**
 * The login keyring made and unlocked, as a password login leaves it: autologin starts the session without the
 * password, so the Secret Service has none and the app (rightly) refuses to keep a job's secrets. `guest/keyring.py`
 * asks the session's own keyring daemon, with the guest's login password (`vm/linux/user-data.template`).
 */
const KEYRING_HELPER = join(dirname(fileURLToPath(import.meta.url)), "../../guest/keyring.py");
const KEYRING_UNLOCKED = "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus python3 /tmp/qa-keyring.py qa";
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
  await guest.exec(DESKTOP_AWAKE);
  await guest.push(KEYRING_HELPER, "/tmp/qa-keyring.py");
  const keyring = (await guest.exec(KEYRING_UNLOCKED)).trim();
  if (!keyring.startsWith("/org/freedesktop/secrets/collection/")) throw new Error(`the guest has no unlocked login keyring: ${keyring}`);
  await guest.exec(`mkdir -p ${appDir}`);
  for (const file of await readdir(buildDir)) {
    if (file !== "SHA256SUMS") await guest.push(join(buildDir, file), `${appDir}/${file}`);
  }
  await guest.push(RPC_READER, `${appDir}/rpc.py`);
  await guest.exec(`chmod +x ${appDir}/*`);
}
