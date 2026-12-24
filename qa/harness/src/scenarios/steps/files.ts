import { fixtureById, type Fixture } from "../../fixtures/catalog.ts";
import { fixtureDigest } from "../../fixtures/content.ts";
import type { RequestRecord } from "../../fixtures/server.ts";
import { guestList, guestSha256, quote } from "../../guest/files.ts";
import { FIXTURE_ORIGIN, type ScenarioContext } from "../../run/context.ts";

/** One piece per connection: the most a resume may fetch again (QA scenarios, "bytes fetched again"). */
export const REFETCH_LIMIT_PER_CONNECTION = 16_000_000;

export function fixtureUrl(id: string): string {
  return `${FIXTURE_ORIGIN}${fixtureById(id).path}`;
}

export function expectedDigest(fixture: Fixture): string {
  return fixtureDigest(fixture.seed, fixture.size);
}

/** What a file in the download folder holds, for the report: its name and SHA-256, or that it is missing. */
export async function downloadedFile(context: ScenarioContext, name: string) {
  const path = `${context.config.guest.downloadsDir}/${name}`;
  const sha256 = await guestSha256(context.guest, path);
  return { path, sha256, describe: () => `${name}: ${sha256 ?? "missing"}` };
}

export function listDownloads(context: ScenarioContext): Promise<string[]> {
  return guestList(context.guest, context.config.guest.downloadsDir);
}

/** Every entry in the download folder whose name starts with the file's name (part files included). */
export async function partFiles(context: ScenarioContext, name: string): Promise<string[]> {
  return (await listDownloads(context)).filter((entry) => entry.startsWith(name) && entry !== name);
}

export async function writeGuestFile(context: ScenarioContext, name: string, content: string): Promise<void> {
  const path = `${context.config.guest.downloadsDir}/${name}`;
  await context.guest.exec(`printf %s ${quote(content)} > ${quote(path)}`);
}

/** Bytes the server sent for the path beyond the file's size: what a resume fetched again. */
export function bytesFetchedAgain(records: RequestRecord[], size: number): number {
  return records.reduce((sum, record) => sum + record.bytesSent, 0) - size;
}

/** The first byte a request asked for, 0 when it asked for the whole file. */
export function rangeStart(record: RequestRecord): number {
  const match = record.range ? /^bytes=(\d+)-/.exec(record.range) : null;
  return match ? Number(match[1]) : 0;
}

/** Requests for the file's bytes (not the one-byte probes). */
export function bodyRequests(records: RequestRecord[]): RequestRecord[] {
  return records.filter((record) => record.range !== "bytes=0-0");
}

export function describeRequests(records: RequestRecord[]): string {
  return records
    .map((r) => `${new Date(r.startedAt).toISOString()} #${r.connection} ${r.method} ${r.range ?? "-"} → ${r.status} ${r.bytesSent} B`)
    .join("\n");
}

/** A size as FEATURES §F-5.1 Columns wants it: the OS convention (decimal on macOS, binary elsewhere), one decimal. */
export function osSize(bytes: number, platform: string): string {
  const base = platform === "macos" ? 1000 : 1024;
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= base && unit < units.length - 1) {
    value /= base;
    unit += 1;
  }
  return unit === 0 ? `${bytes} B` : `${value.toFixed(1)} ${units[unit]}`;
}
