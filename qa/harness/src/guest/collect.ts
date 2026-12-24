import { join } from "node:path";
import { APP_STDERR } from "../app/session.ts";
import type { Guest } from "./ssh.ts";

const STATE_ARCHIVE = "/tmp/qa-state.tgz";
const STATE_FOLDERS = "~/.local/share/bitwire ~/.config/bitwire ~/.local/state/bitwire ~/.cache/bitwire";

/** Copies the engine's data and config folders (database, logs, settings) and the session journal into the evidence. */
export async function collectGuestState(guest: Guest, evidenceDir: string): Promise<void> {
  const existing = `$(for d in ${STATE_FOLDERS}; do [ -e "$d" ] && echo "$d"; done)`;
  await guest.exec(`tar -czf ${STATE_ARCHIVE} ${existing} 2>/dev/null; test -f ${STATE_ARCHIVE} || tar -czf ${STATE_ARCHIVE} -T /dev/null`);
  await guest.fetch(STATE_ARCHIVE, join(evidenceDir, "guest-state.tgz"));
  await guest.exec("journalctl --user -b --no-pager -o short-precise > /tmp/qa-journal.txt 2>&1; true");
  await guest.fetch("/tmp/qa-journal.txt", join(evidenceDir, "guest-journal.txt"));
  await guest.exec(`touch ${APP_STDERR}`);
  await guest.fetch(APP_STDERR, join(evidenceDir, "app-stderr.txt"));
}
