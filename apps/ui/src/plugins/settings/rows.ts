// What Settings → Plugins says of each plugin (FEATURES §5 "Plugins"): its
// status row and switch, and its capabilities in words.

import { message, sentence, type Words } from "../../i18n";
import { formatSize } from "../../jobs/format";
import type { CapabilityView, PluginView } from "../wire";
import { shownText } from "../text";

export interface StatusRow {
  /** Shown under the name; none for an enabled or disabled plugin. */
  note?: { severity: "info" | "danger"; text: Words };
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
      return { note: { severity: "info", text: message("plugins-update-needs-approval-note") }, isOn: true, isSwitchDisabled: false };
    case "faulted":
      return { note: { severity: "danger", text: message("plugins-faulted") }, isOn: false, isSwitchDisabled: false };
    case "blocklisted":
      return { note: { severity: "danger", text: sentence("plugins-removed-by-bitwire", { reason: shownText(plugin.blockReason ?? message("plugins-no-reason-given"), "prose") }) }, isOn: false, isSwitchDisabled: true };
  }
}

const TITLE_IDS: Readonly<Record<CapabilityView["name"], string>> = {
  network: "plugins-title-network",
  sockets: "plugins-title-sockets",
  credentials: "plugins-title-credentials",
  storage: "plugins-title-storage",
  "files.read": "plugins-title-files-read",
  "files.write": "plugins-title-files-write",
  "files.fs": "plugins-title-files-fs",
  exec: "plugins-title-exec",
  "engine.jobs": "plugins-title-engine-jobs",
  notify: "plugins-title-notify",
};

const RISK_IDS: Readonly<Record<CapabilityView["risk"], string>> = { low: "plugins-risk-low", medium: "plugins-risk-medium", high: "plugins-risk-high" };

const ACCESS_IDS: Readonly<Record<"read" | "write" | "control", string>> = { read: "plugins-access-read", write: "plugins-access-write", control: "plugins-access-control" };

const list = (items: readonly string[]) => new Intl.ListFormat("en", { type: "conjunction" }).format(items.map((item) => shownText(item, "value")));

/** What the scope limits the capability to, in words; empty when it has no limit worth saying. */
function scopeParts(capability: CapabilityView): string[] {
  const scope = capability.scope;
  const hosts = [...(scope.hosts ?? []), ...(scope.fieldHosts ?? []).map((entry) => entry.host)];
  return [
    scope.isAnyHost === true ? message("plugins-scope-any-server") : "",
    hosts.length > 0 ? list(hosts) : "",
    scope.ports === undefined ? "" : message("plugins-scope-ports", { ports: scope.ports.join(", ") }),
    scope.isLocal === true ? message("plugins-scope-this-device") : "",
    scope.keys === undefined ? "" : message("plugins-scope-keys", { keys: list(scope.keys) }),
    scope.purpose === undefined ? "" : shownText(scope.purpose, "prose"),
    scope.quota === undefined ? "" : message("plugins-scope-up-to", { size: formatSize(scope.quota, 1000) }),
    scope.programs === undefined ? "" : list(scope.programs),
    scope.access === undefined ? "" : message(ACCESS_IDS[scope.access]),
    scope.folders === undefined ? "" : scope.folders.length === 0 ? message("plugins-scope-no-folder") : list(scope.folders),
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
  const scope = capability.state === "unavailable" ? message("plugins-not-available-device") : scopeParts(capability).join(" · ");
  return { title: message(TITLE_IDS[capability.name]), scope, risk: message(RISK_IDS[capability.risk]), state: capability.state };
}
