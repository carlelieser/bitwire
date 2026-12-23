import { describe, expect, it } from "vitest";

import { sectionsFor } from "../../settings/catalog";
import type { CapabilityView, PluginView } from "../wire";
import { capabilityRow, newHosts, statusRow } from "./rows";

const plugin = (status: PluginView["status"], blockReason?: string): PluginView => ({ id: "p", name: "P", version: "1", description: "", status, isSideloaded: false, hasUi: false, capabilities: [], ...(blockReason === undefined ? {} : { blockReason }) });

const network = (scope: CapabilityView["scope"]): CapabilityView => ({ name: "network", scope, risk: "medium", isOptional: false, state: "granted" });

describe("Settings → Plugins rows", () => {
  it("say each status as FEATURES' table does", () => {
    expect(statusRow(plugin("enabled"))).toEqual({ isOn: true, isSwitchDisabled: false });
    expect(statusRow(plugin("disabled"))).toEqual({ isOn: false, isSwitchDisabled: false });
    expect(statusRow(plugin("updateNeedsApproval"))).toEqual({ note: { severity: "info", text: "Update needs approval" }, isOn: true, isSwitchDisabled: false });
    expect(statusRow(plugin("faulted"))).toEqual({ note: { severity: "danger", text: "Turned off after repeated errors" }, isOn: false, isSwitchDisabled: false });
    expect(statusRow(plugin("blocklisted", "<b>malware</b>\u202E"))).toEqual({ note: { severity: "danger", text: "Removed by Bitwire: <b>malware</b>" }, isOn: false, isSwitchDisabled: true });
  });

  it("put a capability's scope and risk in words, and the device's lack of it", () => {
    expect(capabilityRow(network({ hosts: ["a.example"], fieldHosts: [{ fieldId: "server", host: "b.example" }] }))).toEqual({ title: "Connect to the internet", scope: "a.example and b.example", risk: "Medium risk", state: "granted" });
    expect(capabilityRow({ name: "engine.jobs", scope: { access: "control" }, risk: "high", isOptional: false, state: "revoked" }).scope).toBe("Can add and control downloads");
    expect(capabilityRow({ name: "files.fs", scope: { folders: [] }, risk: "high", isOptional: true, state: "revoked" }).scope).toBe("No folder chosen yet");
    expect(capabilityRow({ name: "exec", scope: { programs: ["ffprobe"] }, risk: "high", isOptional: true, state: "unavailable" }).scope).toBe("Not available on this device");
    expect(capabilityRow({ name: "sockets", scope: { hosts: ["localhost"], ports: [9091], isLocal: true }, risk: "medium", isOptional: false, state: "granted" }).scope).toBe("localhost · Ports 9091 · This device only");
  });

  it("ask to allow only the hosts a url field adds", () => {
    const capabilities = [network({ hosts: ["api.github.com"], fieldHosts: [{ fieldId: "server", host: "ntfy.sh" }] })];
    expect(newHosts(["https://ntfy.sh/topic", "https://api.github.com", "https://push.example.org/x", "https://push.example.org/y", "not a url"], capabilities)).toEqual(["push.example.org"]);
    expect(newHosts(["https://anything.example"], [network({ isAnyHost: true })])).toEqual([]);
    expect(newHosts(["https://a.example"], [])).toEqual(["a.example"]);
  });

  it("list the Plugins section only with an engine that has plugins", () => {
    expect(sectionsFor("MacIntel").map((section) => section.id)).not.toContain("plugins");
    expect(sectionsFor("MacIntel", true).map((section) => section.id)).toContain("plugins");
  });
});
