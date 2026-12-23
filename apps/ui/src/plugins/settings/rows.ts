// What Settings → Plugins says of each plugin (FEATURES §5 "Plugins"): its
// status row and switch, and its capabilities in words.

import { formatSize } from "../../jobs/format";
import type { CapabilityView, PluginView } from "../wire";
import { shownText } from "../text";

export interface StatusRow {
  /** Shown under the name; none for an enabled or disabled plugin. */
  note?: { severity: "info" | "danger"; text: string };
  isOn: boolean;
  isSwitchDisabled: boolean;
}

export function statusRow(plugin: PluginView): StatusRow {
  switch (plugin.status) {
    case "enabled":
      return { isOn: true, isSwitchDisabled: false };
    case "disabled":
      return { isOn: false, isSwitchDisabled: false };
    case "updateNeedsApproval":
      return { note: { severity: "info", text: "Update needs approval" }, isOn: true, isSwitchDisabled: false };
    case "faulted":
      return { note: { severity: "danger", text: "Turned off after repeated errors" }, isOn: false, isSwitchDisabled: false };
    case "blocklisted":
      return { note: { severity: "danger", text: `Removed by Bitwire: ${shownText(plugin.blockReason ?? "no reason given", "prose")}` }, isOn: false, isSwitchDisabled: true };
  }
}

const TITLES: Readonly<Record<CapabilityView["name"], string>> = {
  network: "Connect to the internet",
  sockets: "Open network connections",
  credentials: "Use saved credentials",
  storage: "Keep its own data",
  "files.read": "Read downloaded files",
  "files.write": "Change downloaded files",
  "files.fs": "Use folders you choose",
  exec: "Run programs",
  "engine.jobs": "See and manage downloads",
  notify: "Show notifications",
};

const RISKS: Readonly<Record<CapabilityView["risk"], string>> = { low: "Low risk", medium: "Medium risk", high: "High risk" };

const ACCESS: Readonly<Record<"read" | "write" | "control", string>> = { read: "Read only", write: "Can add downloads", control: "Can add and control downloads" };

const list = (items: readonly string[]) => new Intl.ListFormat("en", { type: "conjunction" }).format(items.map((item) => shownText(item, "value")));

/** What the scope limits the capability to, in words; empty when it has no limit worth saying. */
function scopeParts(capability: CapabilityView): string[] {
  const scope = capability.scope;
  const hosts = [...(scope.hosts ?? []), ...(scope.fieldHosts ?? []).map((entry) => entry.host)];
  return [
    scope.isAnyHost === true ? "Any server" : "",
    hosts.length > 0 ? list(hosts) : "",
    scope.ports === undefined ? "" : `Ports ${scope.ports.join(", ")}`,
    scope.isLocal === true ? "This device only" : "",
    scope.keys === undefined ? "" : `Keys: ${list(scope.keys)}`,
    scope.purpose === undefined ? "" : shownText(scope.purpose, "prose"),
    scope.quota === undefined ? "" : `Up to ${formatSize(scope.quota, 1000)}`,
    scope.programs === undefined ? "" : list(scope.programs),
    scope.access === undefined ? "" : ACCESS[scope.access],
    scope.folders === undefined ? "" : scope.folders.length === 0 ? "No folder chosen yet" : list(scope.folders),
  ].filter((part) => part !== "");
}

export interface CapabilityRow {
  title: string;
  scope: string;
  risk: string;
  /** A granted one can be revoked; a revoked one granted again; an unavailable one neither. */
  state: CapabilityView["state"];
}

export function capabilityRow(capability: CapabilityView): CapabilityRow {
  const scope = capability.state === "unavailable" ? "Not available on this device" : scopeParts(capability).join(" · ");
  return { title: TITLES[capability.name], scope, risk: RISKS[capability.risk], state: capability.state };
}

/** The hosts `url` fields name that the network grant lacks: saving asks to allow each. */
export function newHosts(urls: readonly string[], capabilities: readonly CapabilityView[]): string[] {
  const network = capabilities.find((capability) => capability.name === "network");
  const known = new Set([...(network?.scope.hosts ?? []), ...(network?.scope.fieldHosts ?? []).map((entry) => entry.host)]);
  const hosts = urls.flatMap((url) => (URL.canParse(url) ? [new URL(url).hostname] : []));
  return [...new Set(hosts)].filter((host) => host !== "" && network?.scope.isAnyHost !== true && !known.has(host));
}
