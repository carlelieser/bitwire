import { describe, expect, it } from "vitest";

import { formatAdded, formatEta, formatSize, percent, secondsLeft, sizeBase, splitName, stateText } from "./format";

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
  });
});
