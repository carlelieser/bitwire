import { describe, expect, it } from "vitest";

import { accessMessage } from "../clipboard/accessMessage";
import { canRestore } from "./actions";
import { search, SECTIONS, sectionsFor } from "./catalog";
import { DEFAULTS, parseClientSettings } from "./client";

describe("the notification switches", () => {
  it("are all on until the person turns one off", () => {
    expect([DEFAULTS.notifyFinished, DEFAULTS.notifyFailed, DEFAULTS.notifyAdded, DEFAULTS.notifyClipboard]).toEqual([true, true, true, true]);
    const stored = parseClientSettings('{"notifyFailed":false,"notifyAdded":"no"}');
    expect([stored.notifyFinished, stored.notifyFailed, stored.notifyAdded, stored.notifyClipboard]).toEqual([true, false, true, true]);
  });
});

describe("the Notifications section", () => {
  it("has a switch per event and the link to the system's settings, on every system", () => {
    for (const platform of ["MacIntel", "Win32", "Linux x86_64"]) {
      const section = sectionsFor(platform).find((candidate) => candidate.id === "notifications");
      expect(Object.values(section?.settings ?? {})).toEqual(["Download finished", "Download failed", "Added while the window is hidden", "Clipboard link detected", "Open system notification settings"]);
    }
  });

  it("follows Appearance and can be restored", () => {
    expect(SECTIONS.map((section) => section.id).slice(0, 3)).toEqual(["general", "appearance", "notifications"]);
    expect(canRestore("notifications")).toBe(true);
  });

  it("is found by searching for the clipboard, along with the monitor itself", () => {
    expect(search(SECTIONS, "clipboard").map((section) => section.id)).toEqual(["general", "notifications"]);
  });
});

describe("what the system's refusal says under the clipboard switch", () => {
  it("warns that macOS blocks Bitwire, and where to allow it", () => {
    expect(accessMessage("blocked")).toEqual({ kind: "warning", text: "macOS is blocking Bitwire from reading the clipboard. Allow it in System Settings → Privacy & Security." });
  });

  it("informs that a desktop shows the clipboard to a focused window only", () => {
    expect(accessMessage("focused-only")).toEqual({ kind: "note", text: "Your desktop only lets Bitwire see the clipboard while its window is focused." });
  });

  it("says nothing when the clipboard can be read", () => {
    expect(accessMessage("allowed")).toBeUndefined();
    expect(accessMessage(undefined)).toBeUndefined();
  });
});
