import { describe, expect, it } from "vitest";

import type { LogEntryView } from "../engine/rpc.gen";
import { clockTime, dayKey, describe as wording } from "./logWording";

const AT = Date.UTC(2026, 11, 21, 14, 3, 22) / 1000;
const RETRY_AT = AT + 40;

type Kinded = Parameters<typeof entry>[0];

function entry(event: Record<string, unknown>): LogEntryView {
  return { seq: 1, at: AT, level: "info", ...event } as LogEntryView;
}

function say(event: Kinded): string {
  return wording(entry(event), { sizeBase: 1000, zone: "UTC", now: AT });
}

describe("describe", () => {
  it.each([
    ["added", { kind: "added" }, "Added"],
    ["started", { kind: "started" }, "Started"],
    ["redirected", { kind: "redirected", to: "https://mirror.example.net/a.iso" }, "Redirected to https://mirror.example.net/a.iso"],
    ["downloading, resumable", { kind: "downloading", totalBytes: 4_700_000_000, hasRanges: true }, "Downloading 4.7 GB, resumable"],
    ["downloading, not resumable", { kind: "downloading", totalBytes: 3_000_000, hasRanges: false }, "Downloading 3.0 MB, not resumable"],
    ["downloading, size unknown", { kind: "downloading", hasRanges: true }, "Downloading size unknown, resumable"],
    ["connection_failed", { kind: "connection_failed", error: "network", message: "cdn1 reset the connection", count: 1, firstAt: AT }, "A connection failed: cdn1 reset the connection. Retrying it."],
    ["connection_failed, merged", { kind: "connection_failed", error: "network", message: "cdn1 timed out", count: 7, firstAt: AT - 90 }, "Connections failed 7 times from 14:01:52 to 14:03:22: cdn1 timed out. Retrying."],
    ["retrying", { kind: "retrying", error: "network", message: "cdn1 answered 503", retryAt: RETRY_AT }, "cdn1 answered 503. Retrying at 14:04:02."],
    ["offline", { kind: "offline" }, "Waiting for the network."],
    ["host_busy", { kind: "host_busy", retryAt: RETRY_AT }, "The server asked to wait until 14:04:02."],
    ["paused by the user", { kind: "paused", reason: "user" }, "Paused"],
    ["paused with all", { kind: "paused", reason: "all" }, "Paused with all downloads"],
    ["paused with its queue", { kind: "paused", reason: "queue" }, "Paused with its queue"],
    ["paused, disk full", { kind: "paused", reason: "disk_full" }, "Paused because the disk is full"],
    ["paused, plugin off", { kind: "paused", reason: "adapter_disabled" }, "Paused because a plugin is off"],
    ["paused for an answer", { kind: "paused", reason: "input_required" }, "Paused until you answer"],
    ["resumed", { kind: "resumed" }, "Resumed"],
    ["verifying", { kind: "verifying" }, "Verifying"],
    ["verified, one", { kind: "verified", algorithms: ["sha256"] }, "Matches its SHA-256 checksum"],
    ["verified, two", { kind: "verified", algorithms: ["sha256", "sha512"] }, "Matches its SHA-256 and SHA-512 checksum"],
    ["checksum_mismatch", { kind: "checksum_mismatch", algorithm: "sha256" }, "Doesn't match its SHA-256 checksum. Downloading again."],
    ["completed", { kind: "completed" }, "Completed"],
    ["failed with a message", { kind: "failed", error: "network", message: "cdn1 closed the connection" }, "Failed: cdn1 closed the connection"],
    ["failed without one", { kind: "failed", error: "tls" }, "Failed"],
    ["failed in Bitwire", { kind: "failed", error: "internal", message: "the swarm job does not fit its torrent" }, "Failed: a problem in Bitwire (the swarm job does not fit its torrent)"],
    ["failed in Bitwire without a message", { kind: "failed", error: "internal" }, "Failed: a problem in Bitwire"],
    ["failed, disk full", { kind: "failed", error: "storage", message: "raw", storage: { kind: "no_space", file: "a.iso" } }, "Failed: couldn't write a.iso: the disk is full"],
    ["failed, no permission", { kind: "failed", error: "storage", storage: { kind: "permission_denied", file: "a.iso" } }, "Failed: couldn't write a.iso: Bitwire can't write to this folder"],
    ["failed, folder gone, no file", { kind: "failed", error: "storage", storage: { kind: "not_found" } }, "Failed: couldn't write the file: the folder is gone"],
    ["failed, name in the way", { kind: "failed", error: "storage", storage: { kind: "already_exists", file: "a.iso" } }, "Failed: couldn't write a.iso: a file of that name is in the way"],
    ["failed, other storage fault", { kind: "failed", error: "storage", message: "Unexpected disk error", storage: { kind: "other", file: "a.iso" } }, "Failed: couldn't write a.iso: Unexpected disk error"],
    ["failed, unlisted storage fault without a message", { kind: "failed", error: "storage", storage: { kind: "other", file: "a.iso" } }, "Failed: couldn't write a.iso"],
    ["failed, unlisted storage fault without a file or message", { kind: "failed", error: "storage", storage: { kind: "other" } }, "Failed: couldn't write the file"],
    ["failed, keychain locked", { kind: "failed", error: "storage", message: "raw", detail: "credentials_unavailable" }, "Failed: keychain unavailable"],
    ["failed, saved cookies unreadable", { kind: "failed", error: "storage", message: "raw", detail: "credentials_unreadable" }, "Failed: saved cookies unreadable"],
    ["failed, a detail this version doesn't know", { kind: "failed", error: "storage", message: "raw", detail: "newer" as never }, "Failed: raw"],
    ["paused for a reason added later", { kind: "paused", reason: "from_the_future" }, "Paused"],
    ["paused for a reason that names a table key", { kind: "paused", reason: "constructor" }, "Paused"],
    ["verified by an algorithm it has no label for", { kind: "verified", algorithms: ["xxh-128", "constructor"] }, "Matches its xxh-128 and constructor checksum"],
    ["stopped", { kind: "stopped" }, "Bitwire quit. Queued again at the next start."],
    ["interrupted", { kind: "interrupted" }, "Bitwire stopped while this was running. Queued again."],
    ["retried", { kind: "retried" }, "Retried"],
    ["link_updated", { kind: "link_updated" }, "Link updated"],
  ])("words %s", (_name, event, text) => {
    expect(say(event as Kinded)).toBe(text);
  });

  it("names the date of a time that is not today", () => {
    const tomorrow = { kind: "retrying", error: "network", message: "cdn1 answered 503", retryAt: AT + 86_400 } as Kinded;
    const busyTomorrow = { kind: "host_busy", retryAt: AT + 86_400 } as Kinded;

    expect(say(tomorrow)).toBe("cdn1 answered 503. Retrying at Dec 22, 2026 14:03:22.");
    expect(say(busyTomorrow)).toBe("The server asked to wait until Dec 22, 2026 14:03:22.");
  });

  it("names the date of a merged failure's first time when it was not today", () => {
    const event = { kind: "connection_failed", error: "network", message: "cdn1 timed out", count: 3, firstAt: AT - 86_400 } as Kinded;

    expect(say(event)).toBe("Connections failed 3 times from Dec 20, 2026 14:03:22 to 14:03:22: cdn1 timed out. Retrying.");
  });

  it("words dates and lists in the locale it is given", () => {
    const verified = entry({ kind: "verified", algorithms: ["sha256", "sha512"] });
    const tomorrow = entry({ kind: "host_busy", retryAt: AT + 86_400 });

    expect(wording(verified, { sizeBase: 1000, zone: "UTC", locale: "de", now: AT })).toBe("Matches its SHA-256 und SHA-512 checksum");
    expect(wording(tomorrow, { sizeBase: 1000, zone: "UTC", locale: "de", now: AT })).toBe("The server asked to wait until 22.12.2026 14:03:22.");
  });

  it("uses the size base the list uses", () => {
    const event = entry({ kind: "downloading", totalBytes: 1_000_000, hasRanges: true });

    expect(wording(event, { sizeBase: 1000, zone: "UTC", now: AT })).toBe("Downloading 1.0 MB, resumable");
    expect(wording(event, { sizeBase: 1024, zone: "UTC", now: AT })).toBe("Downloading 976.6 KB, resumable");
  });

  it("names an entry of a kind it does not know without passing on engine text", () => {
    expect(say({ kind: "from_the_future", message: "raw" } as unknown as Kinded)).toBe("An event this version doesn't know");
  });
});

describe("clockTime", () => {
  it("writes HH:MM:SS on a 24-hour clock in the zone", () => {
    expect(clockTime(Date.UTC(2026, 11, 21, 0, 5, 9) / 1000, "UTC")).toBe("00:05:09");
    expect(clockTime(AT, "Asia/Tokyo")).toBe("23:03:22");
  });
});

describe("dayKey", () => {
  it("tells days apart in the zone", () => {
    const lateUtc = Date.UTC(2026, 11, 21, 23, 30, 0) / 1000;

    expect(dayKey(lateUtc, "UTC")).toBe("2026-12-21");
    expect(dayKey(lateUtc, "Asia/Tokyo")).toBe("2026-12-22");
  });
});
