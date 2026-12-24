import type { Guest } from "./ssh.ts";

/** SHA-256 of a guest file, or undefined when it does not exist. */
export async function guestSha256(guest: Guest, path: string): Promise<string | undefined> {
  const out = await guest.exec(`[ -f ${quote(path)} ] && sha256sum ${quote(path)} | cut -d' ' -f1 || true`);
  return out.trim() || undefined;
}

/** Names of the entries in a guest folder, sorted. */
export async function guestList(guest: Guest, dir: string): Promise<string[]> {
  const out = await guest.exec(`ls -1A ${quote(dir)} 2>/dev/null || true`);
  return out.split("\n").filter(Boolean).sort();
}

export function quote(path: string): string {
  return `'${path.replaceAll("'", "'\\''")}'`;
}
