import { describe, expect, it } from "vitest";

import { plain } from "../../i18n";
import type { CapabilityView } from "../wire";
import { understandingWords } from "./capabilityWords";
import { capabilitySentence, extensionLine } from "./sentences";

const capability = (name: CapabilityView["name"], scope: CapabilityView["scope"], risk: CapabilityView["risk"] = "medium"): CapabilityView => ({ name, scope, risk, isOptional: false, state: "granted" });

describe("capability sentences", () => {
  it("say each capability as FEATURES' install review table does", () => {
    expect(capabilitySentence(capability("network", { hosts: ["api.github.com", "github.com"] }))).toBe("Connect to api.github.com and github.com");
    expect(capabilitySentence(capability("network", { isAnyHost: true }))).toBe("Connect to any website");
    expect(capabilitySentence(capability("network", { hosts: ["nas.local"], isLocal: true }))).toBe("Connect to devices on your network: nas.local");
    expect(capabilitySentence(capability("network", { isFromFields: true }))).toBe("Connect to servers you enter in its settings");
    expect(capabilitySentence(capability("sockets", { hosts: ["tracker.example"], ports: [6969, 443] }))).toBe("Open direct connections to tracker.example:6969 and tracker.example:443, bypassing your proxy");
    expect(capabilitySentence(capability("credentials", { keys: ["token"], purpose: "Sign in to GitHub" }))).toBe("Store secrets (token): Sign in to GitHub");
    expect(capabilitySentence(capability("storage", { quota: 5_000_000 }))).toBe("Store up to 5.0 MB of its own data");
    expect(capabilitySentence(capability("files.read", {}))).toBe("Read the files of downloads it processes");
    expect(capabilitySentence(capability("files.write", {}))).toBe("Change the files of downloads it processes");
    expect(capabilitySentence(capability("files.fs", {}))).toBe("Access folders you choose");
    expect(capabilitySentence(capability("exec", { programs: ["ffprobe"] }))).toBe("Run programs on this computer: ffprobe");
    expect(["read", "write", "control"].map((access) => capabilitySentence(capability("engine.jobs", { access: access as "read" })))).toEqual(["See your downloads", "See, add, and label downloads", "Control and remove your downloads and speed limits"]);
    expect(capabilitySentence(capability("notify", {}))).toBe("Show notifications");
  });

  it("name every high-risk capability in the I understand line, and none without one", () => {
    expect(plain(understandingWords([capability("exec", { programs: ["ffprobe"] }, "high"), capability("notify", {}, "low"), capability("files.fs", {}, "high")]) ?? "")).toBe("I understand this plugin can run programs on this computer: ffprobe and access folders you choose");
    expect(understandingWords([capability("notify", {}, "low")])).toBeUndefined();
  });
});

describe("what a package adds", () => {
  it("says a notifier as FEATURES' install review does", () => {
    expect(plain(extensionLine({ kind: "notifier", name: "alerts" }))).toBe("Sends alerts about your downloads: alerts");
  });
});
