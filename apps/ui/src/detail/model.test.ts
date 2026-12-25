import { describe, expect, it } from "vitest";

import type { ConnectionView, JobView } from "../engine/rpc.gen";
import { plain } from "../i18n";
import { averageSpeed, combine, connectionStatus, connectionSummary, formatRange, problem, resumable, runSeconds } from "./model";

const row = (overrides: Partial<JobView>) => ({
  job: { id: "j", queue: "q", name: "a.iso", input: "https://example.com/a.iso", state: "active", completedBytes: 0, createdAt: 0, ...overrides } as JobView,
  speed: 0,
  connections: 0,
  revision: 0,
});

/** The problem with its text as plain text. */
const plainProblem = (found: ReturnType<typeof problem>) => (found === undefined ? undefined : { ...found, text: plain(found.text) });

describe("problem", () => {
  it("offers what fixes each failure", () => {
    const fix = (kind: string) => problem({ state: "failed", error: { kind } }, 1000)?.action?.does;

    expect(fix("link_expired")).toBe("updateLink");
    expect(fix("no_source")).toBe("updateLink");
    expect(fix("checksum_mismatch")).toBe("restart");
    expect(fix("network")).toBe("retry");
    expect(fix("a_kind_from_a_newer_engine")).toBe("retry");
  });

  it("says a failure of Bitwire's own is not its source's, keeping the engine's message for the Log", () => {
    const failed = problem({ state: "failed", error: { kind: "internal", message: "the swarm job does not fit its torrent" } }, 1000);

    expect(failed).toEqual({
      text: "This download failed because of a problem in Bitwire, not in its source. Retry it; if it fails again, remove it and add it again. Please report the problem, with the file from Settings → Advanced → Export diagnostics.",
      action: { label: "Retry", does: "retry" },
    });
  });

  it("says what the engine said about failures without words of their own", () => {
    const text = (error: { kind: string; message?: string }) => problem({ state: "failed", error }, 1000)?.text;

    expect(text({ kind: "http_status", message: "example.com answered 500" })).toBe("example.com answered 500");
    expect(text({ kind: "http_status" })).toBe("The server answered with an error.");
    expect(text({ kind: "link_expired", message: "example.com answered 410" })).toBe("The link no longer works.");
  });

  it("words a credential store failure from its detail, not from the message", () => {
    const failed = (detail: "credentials_unavailable" | "credentials_unreadable") =>
      problem({ state: "failed", error: { kind: "storage", message: "the credential store could not be reached: locked", detail } }, 1000);

    expect(failed("credentials_unavailable")).toEqual({
      text: "Bitwire couldn't reach the system keychain. Unlock it, then retry.",
      action: { label: "Retry", does: "retry" },
    });
    expect(failed("credentials_unreadable")).toEqual({ text: "This download's saved cookies and headers can't be read." });
  });

  it("words a withdrawn certificate with its link's host and no fix, since Retry is the pane's own", () => {
    const failed = problem({ state: "failed", input: "https://files.example.org/a.iso", error: { kind: "tls", message: "an engine message", detail: "revoked_certificate" } }, 1000);

    expect(plainProblem(failed)).toEqual({
      text: "The certificate of files.example.org was withdrawn by the authority that issued it, so Bitwire won't connect to it. Try again later, or ask the site's owner.",
    });
  });

  it("words a certificate whose status is unknown with its link's host and no fix, since Retry is the pane's own", () => {
    const failed = problem({ state: "failed", input: "https://files.example.org/a.iso", error: { kind: "tls", message: "an engine message", detail: "revocation_unknown" } }, 1000);

    expect(plainProblem(failed)).toEqual({
      text: "Bitwire couldn't check whether the certificate of files.example.org is still valid, so it didn't connect. Check your connection, then try again.",
    });
  });

  it("words each name clash from its detail, not from the message, and offers Retry, which checks the name again", () => {
    const failed = (detail?: "conflict_skip" | "conflict_fail" | "folder_in_the_way" | "file_in_the_way") =>
      problem({ state: "failed", error: { kind: "file_exists", message: "an engine message", ...(detail === undefined ? {} : { detail }) } }, 1000);
    const retry = { label: "Retry", does: "retry" };

    expect(failed("conflict_skip")).toEqual({ text: "A file in the folder already has this name, so the download was skipped. Move that file or rename this download with Edit…, then retry.", action: retry });
    expect(failed("conflict_fail")?.text).toBe("A file in the folder already has this name, so the download stopped. Move that file or rename this download with Edit…, then retry.");
    expect(failed()?.text).toBe(failed("conflict_fail")?.text);
    expect(failed("folder_in_the_way")).toEqual({
      text: "A folder in the download's folder has this name, and a download never replaces a folder. Move the folder or rename this download with Edit…, then retry.",
      action: retry,
    });
    expect(failed("file_in_the_way")).toEqual({
      text: "A file in the download's folder has this torrent's folder name, and a download never replaces a file it didn't place. Move or rename that file, then retry.",
      action: retry,
    });
  });

  it("says every numbered name is taken, leaving out renaming for a torrent, whose rename is not built", () => {
    const failed = (name: string, input: string) =>
      problem({ state: "failed", name, input, error: { kind: "file_exists", message: "an engine message", detail: "names_exhausted" } }, 1000);
    const retry = { label: "Retry", does: "retry" };

    expect(plainProblem(failed("a.iso", "https://example.com/a.iso"))).toEqual({
      text: "Every numbered name up to a.iso (9999) is taken in this folder. Move or remove some of those files, or rename this download with Edit…, then retry.",
      action: retry,
    });
    expect(plainProblem(failed("album", "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"))).toEqual({
      text: "Every numbered name up to album (9999) is taken in this folder. Move or remove some of those files, then retry.",
      action: retry,
    });
  });

  it("words each sign-in failure from its detail, not from the message", () => {
    const failed = (detail: "sign_in_needed" | "sign_in_not_sent" | "sign_in_rejected" | "proxy_sign_in_needed") =>
      problem({ state: "failed", input: "https://cdn.example.net/a.iso", error: { kind: "auth_required", message: "cdn.example.net asked for a sign-in", detail, challenge: { origin: "https://cdn.example.net", schemes: ["basic"] } } }, 1000)?.text;

    expect(failed("sign_in_needed")).toBe("The server needs a sign-in.");
    expect(failed("sign_in_not_sent")).toBe("Another site asked for a sign-in. This download's credentials only go to its own site.");
    expect(failed("sign_in_rejected")).toBe("The server refused the sign-in.");
    expect(failed("proxy_sign_in_needed")).toBe("The proxy needs a sign-in.");
  });

  it("stays quiet about pauses the user made and running jobs", () => {
    expect(problem({ state: "paused", pausedReason: "user" }, 1000)).toBeUndefined();
    expect(problem({ state: "paused", pausedReason: "queue" }, 1000)).toBeUndefined();
    expect(problem({ state: "active" }, 1000)).toBeUndefined();
    expect(problem({ state: "paused", pausedReason: "disk_full" }, 1000)?.action?.does).toBe("resume");
  });

  it("names the full volume and what it lacks, in the user's size units", () => {
    const full = { state: "paused", pausedReason: "disk_full", diskFull: { volume: "Backup", neededBytes: 2_500_000_000 } } as const;

    expect(problem(full, 1000)?.text).toBe("Backup is full. Needs 2.5 GB more.");
    expect(problem(full, 1024)?.text).toBe("Backup is full. Needs 2.3 GB more.");
    expect(problem(full, 1000)?.action?.does).toBe("resume");
  });

  it("names the volume alone when the room it lacks is unknown", () => {
    const full = { state: "paused", pausedReason: "disk_full", diskFull: { volume: "Backup" } } as const;

    expect(problem(full, 1000)?.text).toBe("Backup ran out of space.");
    expect(problem(full, 1000)?.action?.does).toBe("resume");
  });

  it("says only that the disk ran out of space when the engine could not read the volume", () => {
    expect(problem({ state: "paused", pausedReason: "disk_full" }, 1000)?.text).toBe("The disk ran out of space.");
  });

  it("names the disk under Bitwire's data, with Resume and no room needed", () => {
    const full = { state: "paused", pausedReason: "disk_full", diskFull: { volume: "Macintosh HD", dataFolder: true } } as const;

    expect(problem(full, 1000)?.text).toBe("Macintosh HD, where Bitwire keeps its data, is full. Free some space on it.");
    expect(problem(full, 1000)?.action?.does).toBe("resume");
  });

  it("says the disk under Bitwire's data is full when its volume is unknown", () => {
    const full = { state: "paused", pausedReason: "disk_full", diskFull: { dataFolder: true } } as const;

    expect(problem(full, 1000)?.text).toBe("The disk where Bitwire keeps its data is full. Free some space on it.");
  });
});

describe("resumable", () => {
  it("answers from range support once the source has been asked", () => {
    expect(resumable({ hasRanges: true })).toBe("Yes");
    expect(resumable({ hasRanges: false })).toBe("No");
    expect(resumable({})).toBeUndefined();
  });
});

describe("run time", () => {
  it("adds the run in progress to the runs before it", () => {
    expect(runSeconds({ elapsedSeconds: 30, startedAt: 1_000 }, 1_045)).toBe(75);
    expect(runSeconds({ elapsedSeconds: 30 }, 1_045)).toBe(30);
    expect(runSeconds({}, 1_045)).toBe(0);
  });

  it("averages the bytes over the time the job ran", () => {
    expect(averageSpeed({ completedBytes: 1_000, elapsedSeconds: 4 })).toBe(250);
    expect(averageSpeed({ completedBytes: 1_000, elapsedSeconds: 0 })).toBe(1_000);
  });
});

describe("combine", () => {
  it("sums sizes and counts states in sidebar order", () => {
    const rows = [row({ state: "failed", completedBytes: 5, totalBytes: 10 }), row({ completedBytes: 20, totalBytes: 30 }), row({ state: "verifying", totalBytes: 1 })];

    expect(combine(rows)).toEqual({
      completedBytes: 25,
      totalBytes: 41,
      states: [
        { state: "downloading", count: 2 },
        { state: "failed", count: 1 },
      ],
    });
  });

  it("gives no total while any size is unknown", () => {
    expect(combine([row({ totalBytes: 10 }), row({})]).totalBytes).toBeUndefined();
  });
});

describe("connections", () => {
  const connection = (overrides: Partial<ConnectionView>): ConnectionView => ({
    remaining: [0, 1],
    bytesPerSecond: 9,
    isRacer: false,
    retries: 0,
    status: "downloading",
    ...overrides,
  });

  it("writes a shared unit once", () => {
    expect(formatRange(120_000_000, 184_000_000, 1000)).toBe("120.0–184.0 MB");
    expect(formatRange(900_000, 2_000_000, 1000)).toBe("900.0 KB–2.0 MB");
  });

  it("sums up the open connections, the target, and what the host allows", () => {
    const open = (count: number) => Array.from({ length: count }, () => connection({}));

    expect(connectionSummary(open(6), { targetConnections: 8, hostConnectionLimit: 8 })).toBe("6 of 8 connections · this host allows 8");
    expect(connectionSummary(open(1), { targetConnections: 1 })).toBe("1 of 1 connection");
    expect(connectionSummary(open(3), { hostConnectionLimit: 4 })).toBe("3 connections · this host allows 4");
    expect(connectionSummary(open(1), {})).toBe("1 connection");
    expect(connectionSummary(open(2), {})).toBe("2 connections");
  });

  it("does not count a range waiting out a retry as open", () => {
    const waiting = connection({ status: "retrying", bytesPerSecond: 0 });

    expect(connectionSummary([connection({}), waiting, connection({ status: "connecting" })], { targetConnections: 3 })).toBe("2 of 3 connections");
  });

  it("labels each connection by its status", () => {
    expect(connectionStatus(connection({ status: "connecting", bytesPerSecond: 0 }))).toBe("Connecting");
    expect(connectionStatus(connection({ status: "retrying", bytesPerSecond: 0 }))).toBe("Retrying");
    expect(connectionStatus(connection({}))).toBe("Downloading");
    expect(connectionStatus(connection({ bytesPerSecond: 0 }))).toBe("Downloading");
    expect(connectionStatus(connection({ status: "stalled", bytesPerSecond: 0 }))).toBe("Stalled");
    expect(connectionStatus(connection({ status: "stalled", isRacer: true }))).toBe("Stalled");
    expect(connectionStatus(connection({ isRacer: true }))).toBe("Racing a slow connection");
  });
});
