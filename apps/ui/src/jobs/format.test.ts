import { describe, expect, it } from "vitest";

import { formatAdded, formatConnections, formatEta, formatRetryIn, formatSize, percent, secondsLeft, sizeBase, splitName, stateText } from "./format";

describe("sizes", () => {
  it("uses decimal units on macOS and binary elsewhere, with one decimal", () => {
    expect(sizeBase("MacIntel")).toBe(1000);
    expect(sizeBase("Win32")).toBe(1024);
    expect(formatSize(4_400_000_000, 1000)).toBe("4.4 GB");
    expect(formatSize(1536, 1024)).toBe("1.5 KB");
    expect(formatSize(512, 1024)).toBe("512 B");
  });

  it("writes an unknown size as a dash", () => {
    expect(formatSize(undefined, 1000)).toBe("—");
  });
});

describe("progress and ETA", () => {
  it("rounds percent down and has none without a size", () => {
    expect(percent({ completedBytes: 999, totalBytes: 1000 })).toBe(99);
    expect(percent({ completedBytes: 5 })).toBeUndefined();
  });

  it("writes coarse times", () => {
    expect(formatEta(undefined)).toBe("—");
    expect(formatEta(20)).toBe("<1 min");
    expect(formatEta(150)).toBe("3 min");
    expect(formatEta(72 * 60)).toBe("1 h 12 min");
    expect(formatEta((2 * 24 + 4) * 3600)).toBe("2 d 4 h");
  });

  it("has no ETA when idle", () => {
    expect(secondsLeft({ completedBytes: 0, totalBytes: 100 }, 0)).toBeUndefined();
    expect(secondsLeft({ completedBytes: 50, totalBytes: 100 }, 10)).toBe(5);
  });
});

describe("added", () => {
  it("is relative within a day", () => {
    expect(formatAdded(1000, 1030)).toBe("Just now");
    expect(formatAdded(1000, 1000 + 12 * 60)).toBe("12 min ago");
    expect(formatAdded(1000, 1000 + 5 * 3600)).toBe("5 h ago");
  });

  it("is a date after a day", () => {
    expect(formatAdded(10 * 86_400 + 43_200, 20 * 86_400, "en-US")).toMatch(/^Jan 1[01], 1970$/);
  });
});

describe("names", () => {
  it("keeps the extension apart so only the stem truncates", () => {
    expect(splitName("ubuntu-24.04-desktop.iso")).toEqual({ stem: "ubuntu-24.04-desktop", extension: ".iso" });
    expect(splitName("dataset.tar.gz")).toEqual({ stem: "dataset", extension: ".tar.gz" });
    expect(splitName(".bashrc")).toEqual({ stem: ".bashrc", extension: "" });
    expect(splitName("README")).toEqual({ stem: "README", extension: "" });
  });
});

describe("state text", () => {
  it("uses sidebar labels, not engine states", () => {
    expect(stateText({ state: "active" })).toEqual({ label: "Downloading", tone: "normal" });
    expect(stateText({ state: "complete" })).toEqual({ label: "Completed", tone: "normal" });
  });

  it("adds the reason and its color when paused for one", () => {
    expect(stateText({ state: "paused", pausedReason: "user" })).toEqual({ label: "Paused", tone: "normal" });
    expect(stateText({ state: "paused", pausedReason: "disk_full" })).toEqual({ label: "Paused · disk full", tone: "warning" });
  });

  it("marks failures in danger with what went wrong", () => {
    expect(stateText({ state: "failed", error: { kind: "link_expired" } })).toEqual({ label: "Failed · link expired", tone: "danger" });
    expect(stateText({ state: "failed", error: { kind: "internal" } })).toEqual({ label: "Failed · problem in Bitwire", tone: "danger" });
  });

  it("words a failure by its detail before its kind", () => {
    const failed = (detail: "credentials_unavailable" | "credentials_unreadable" | "unresolved_host") => stateText({ state: "failed", error: { kind: "storage", detail } }).label;

    expect(failed("credentials_unavailable")).toBe("Failed · keychain unavailable");
    expect(failed("credentials_unreadable")).toBe("Failed · saved cookies unreadable");
    expect(failed("unresolved_host")).toBe("Failed · can't write the file");
  });

  it("says a certificate was withdrawn, or that its status is unknown", () => {
    const failed = (detail: "revoked_certificate" | "revocation_unknown") => stateText({ state: "failed", error: { kind: "tls", message: "an engine message", detail } });

    expect(failed("revoked_certificate")).toEqual({ label: "Failed · certificate withdrawn", tone: "danger" });
    expect(failed("revocation_unknown")).toEqual({ label: "Failed · certificate status unknown", tone: "danger" });
  });

  it("says the proxy is not set once a manual proxy with no host or port failed the download, and never names an empty proxy", () => {
    const failed = stateText({ state: "failed", error: { kind: "network", message: "request to files.example failed: the manual proxy has no host or port", detail: "proxy_not_set" } });

    expect(failed).toEqual({ label: "Failed · proxy not set", tone: "danger" });
    expect(failed.label).not.toMatch(/\bthe proxy\b/i);
  });

  it("counts down to the retry as any waiting download does while a manual proxy with no host or port is retried", () => {
    const now = 1_000;

    expect(stateText({ state: "waiting", retryAt: now + 90, error: { kind: "network", detail: "proxy_not_set" } }, now)).toEqual(stateText({ state: "waiting", retryAt: now + 90 }, now));
    expect(stateText({ state: "waiting", retryAt: now + 90 }, now).label).toMatch(/^Waiting · retry in /);
  });

  it("says no free name is left when every numbered name is taken", () => {
    expect(stateText({ state: "failed", error: { kind: "file_exists", detail: "names_exhausted" } }).label).toBe("Failed · no free name");
  });

  it("words each sign-in failure by its detail, never the engine's message", () => {
    const signIn = (detail: "sign_in_needed" | "sign_in_not_sent" | "sign_in_rejected" | "proxy_sign_in_needed") =>
      stateText({ state: "failed", error: { kind: "auth_required", message: "127.0.0.1 asked for a sign-in", detail } }).label;

    expect(signIn("sign_in_needed")).toBe("Failed · sign-in needed");
    expect(signIn("sign_in_not_sent")).toBe("Failed · sign-in not sent");
    expect(signIn("sign_in_rejected")).toBe("Failed · sign-in refused");
    expect(signIn("proxy_sign_in_needed")).toBe("Failed · proxy sign-in needed");
  });
});

describe("waiting state text", () => {
  const waiting = (retryAt: number | undefined, now: number | undefined) => stateText({ state: "waiting", retryAt }, now).label;

  it("counts down in seconds under a minute", () => {
    expect(waiting(1_030, 1_000)).toBe("Waiting · retry in 30 s");
    expect(waiting(1_030, 1_029.5)).toBe("Waiting · retry in 1 s");
  });

  it("uses the ETA format from a minute up", () => {
    expect(waiting(1_060, 1_000)).toBe("Waiting · retry in 1 min");
    expect(waiting(1_000 + 3 * 60, 1_000)).toBe("Waiting · retry in 3 min");
    expect(waiting(1_000 + 4_320, 1_000)).toBe("Waiting · retry in 1 h 12 min");
  });

  it("says plain Waiting once the time has come or passed", () => {
    expect(waiting(1_000, 1_000)).toBe("Waiting");
    expect(waiting(1_000, 1_005)).toBe("Waiting");
  });

  it("says plain Waiting without a retry time or a clock", () => {
    expect(waiting(undefined, 1_000)).toBe("Waiting");
    expect(waiting(1_030, undefined)).toBe("Waiting");
  });

  it("shows no countdown for a state that is not waiting", () => {
    expect(stateText({ state: "active", retryAt: 1_030 }, 1_000).label).toBe("Downloading");
  });

  it("rounds a part of a second up, and never writes 60 s", () => {
    expect(formatRetryIn(0.2)).toBe("1 s");
    expect(formatRetryIn(59.5)).toBe("1 min");
  });
});

describe("formatConnections", () => {
  it("shows the count while connections are open and nothing otherwise", () => {
    expect(formatConnections(6)).toBe("6");
    expect(formatConnections(0)).toBe("");
  });
});
