import { describe, expect, it } from "vitest";

import { accessMessage } from "../clipboard/accessMessage";
import { permissionMessage } from "../notify/permissionMessage";
import { canRestore } from "./actions";
import { search, sections, sectionsFor } from "./catalog";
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
    expect(sections().map((section) => section.id).slice(0, 3)).toEqual(["general", "appearance", "notifications"]);
    expect(canRestore("notifications")).toBe(true);
  });

  it("is found by searching for the clipboard, along with the monitor itself", () => {
    expect(search(sections(), "clipboard").map((section) => section.id)).toEqual(["general", "notifications"]);
  });
});

describe("what the system's refusal says under the clipboard switch", () => {
  it("warns that macOS blocks Bitwire, and where to allow it", () => {
    expect(accessMessage({ kind: "known", value: "blocked" })).toEqual({ kind: "warning", text: "macOS is blocking Bitwire from reading the clipboard. Allow it in System Settings → Privacy & Security." });
  });

  it("informs that a desktop shows the clipboard to a focused window only", () => {
    expect(accessMessage({ kind: "known", value: "focused-only" })).toEqual({ kind: "note", text: "Your desktop only lets Bitwire see the clipboard while its window is focused." });
  });

  it("warns, with why, when the system can't be asked", () => {
    expect(accessMessage({ kind: "failed", reason: "The clipboard can't be watched." })).toEqual({ kind: "warning", text: "Bitwire can't tell whether it may read the clipboard: The clipboard can't be watched." });
  });

  it("says nothing when the clipboard can be read, or before the system answered", () => {
    expect(accessMessage({ kind: "known", value: "allowed" })).toBeUndefined();
    expect(accessMessage({ kind: "waiting" })).toBeUndefined();
  });
});

describe("what the system allows of notifications, above the switches", () => {
  it("warns when notifications are off for Bitwire, and informs before the system asked", () => {
    expect(permissionMessage({ kind: "known", value: "denied" })).toEqual({ severity: "warning", text: "Notifications are turned off for Bitwire in the system settings, so none will appear while the window is hidden." });
    expect(permissionMessage({ kind: "known", value: "unknown" })).toEqual({ severity: "info", text: "The system will ask whether Bitwire may show notifications the first time one is due." });
  });

  it("informs that Bitwire run as administrator is answered only on the screen", () => {
    expect(permissionMessage({ kind: "known", value: "screenOnly" })).toEqual({
      severity: "info",
      text: "Bitwire is running as administrator, so a notification can be answered only while it is on the screen, not from the Action Center.",
    });
  });

  it("warns, with why, when the system can't be asked", () => {
    expect(permissionMessage({ kind: "failed", reason: "No bundle." })).toEqual({ severity: "warning", text: "Bitwire can't tell whether it may show notifications: No bundle." });
  });

  it("says nothing when the system allows all, does not say, or has not answered", () => {
    expect(permissionMessage({ kind: "known", value: "granted" })).toBeUndefined();
    expect(permissionMessage({ kind: "known", value: "unreported" })).toBeUndefined();
    expect(permissionMessage({ kind: "waiting" })).toBeUndefined();
  });
});
