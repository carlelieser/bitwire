import { press, typeText } from "../../app/ui.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";

export const SESSION = "WAYLAND_DISPLAY=wayland-0 XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus";
/** Where the start script notes, per start, whether the launcher handed it each token variable (never the value). */
export const LAUNCH_NOTES = "/tmp/qa-launch-env.txt";
/** A point on the main window's title bar that Files does not cover (1440 × 900 framebuffer). */
export const TITLE_BAR_POINT = { x: 200, y: 49 };
export const LAUNCH_STDERR = "/tmp/qa-launcher.stderr";
/** Untraced starts: each process's stderr in `<pid>.stderr` here, and how long each lived. */
export const LAUNCH_STDERR_DIR = "/tmp/qa-launcher";
export const LAUNCH_TIMES = "/tmp/qa-launch-times.txt";

/**
 * What the launcher entries run: notes whether each token variable is set, then becomes the app. With `trace` as its
 * second argument the app runs with the Wayland protocol trace on and its stderr appended to `LAUNCH_STDERR`; without it, each process's stderr goes to its own file and its lifetime is noted. Of a token only its length and the bytes outside printable ASCII are noted.
 */
const START_SCRIPT = `#!/bin/sh
for name in XDG_ACTIVATION_TOKEN DESKTOP_STARTUP_ID; do
  eval "value=\\\${$name:-}"
  if [ -n "$value" ]; then
    outside=$(printf %s "$value" | LC_ALL=C tr -d '!-~' | wc -c)
    odd=$(printf %s "$value" | LC_ALL=C tr -d '!-~' | od -An -tx1 | tr -s ' \\n' ' ')
    echo "$1 $name set, \${#value} bytes, $outside outside 0x21-0x7E (those bytes, hex:$odd)"
  else echo "$1 $name unset"; fi
done >> ${LAUNCH_NOTES}
if [ "\${2:-}" = trace ]; then WAYLAND_DEBUG=1 exec /home/qa/app/bitwire-desktop 2>> ${LAUNCH_STDERR}; fi
# The app replaces this shell, so a watcher notes when that process began and ended (50 ms steps).
( began=$(date +%s%3N); while kill -0 $$ 2>/dev/null; do sleep 0.05; done; echo "$1 pid $$ lived $(( $(date +%s%3N) - began )) ms" >> ${LAUNCH_TIMES} ) >/dev/null 2>&1 &
exec /home/qa/app/bitwire-desktop 2>> ${LAUNCH_STDERR_DIR}/$$.stderr
`;

export type LauncherEntry = { file: string; name: string; hasStartupNotify: boolean; isTraced?: boolean };

const entryText = (entry: LauncherEntry) =>
  `[Desktop Entry]\nType=Application\nName=${entry.name}\nExec=/home/qa/app/qa-start.sh ${entry.file}${entry.isTraced ? " trace" : ""}\nTerminal=false\n${entry.hasStartupNotify ? "StartupNotify=true\n" : ""}`;

const writeFile = (context: ScenarioContext, path: string, text: string) => context.guest.exec(`echo ${Buffer.from(text).toString("base64")} | base64 -d > ${path}`);

/** Writes the start script and the launcher entries (the guest holds bare binaries, so QA supplies the entries), and waits until GNOME can list them. */
export async function installLauncherEntries(context: ScenarioContext, entries: LauncherEntry[]): Promise<void> {
  await context.guest.exec(`mkdir -p ~/.local/share/applications ${LAUNCH_STDERR_DIR}`);
  await writeFile(context, "/home/qa/app/qa-start.sh", START_SCRIPT);
  await context.guest.exec("chmod +x /home/qa/app/qa-start.sh");
  for (const entry of entries) await writeFile(context, `/home/qa/.local/share/applications/${entry.file}.desktop`, entryText(entry));
  await context.guest.exec(`${SESSION} update-desktop-database ~/.local/share/applications 2>/dev/null; true`);
  await new Promise((resolve) => setTimeout(resolve, 10_000));
}

/** Starts an entry as a person does: the Super key, its name typed into Activities, Enter. */
export async function startFromLauncher(context: ScenarioContext, entry: LauncherEntry, label: string): Promise<void> {
  await press(context.hypervisor, ["meta_l"]);
  await new Promise((resolve) => setTimeout(resolve, 2_000));
  await typeText(context.hypervisor, entry.name.toLowerCase());
  await new Promise((resolve) => setTimeout(resolve, 2_000));
  await context.evidence.step(`${label}-search`);
  await press(context.hypervisor, ["ret"]);
}

/** The start script's note for the entry's latest start: which token variables the launcher set. */
export async function launchNote(context: ScenarioContext, entry: LauncherEntry): Promise<string> {
  const notes = await waitFor("the start script's note", 10_000, async () => (await context.guest.exec(`grep -- '^${entry.file} ' ${LAUNCH_NOTES} 2>/dev/null | tail -2 || true`)).trim() || undefined).catch(() => "");
  return notes.replaceAll("\n", "; ") || "the entry's start script did not run";
}

/** Opens a new Files window, which GNOME puts in front. */
export async function openFilesWindow(context: ScenarioContext): Promise<void> {
  await context.guest.exec(`${SESSION} nohup nautilus --new-window >/dev/null 2>&1 &`);
}
