// What a capability lets a plugin do, as one sentence: the install review's
// rows, the update approval's new capabilities, and the warning before a
// high-risk capability is allowed again (FEATURES §5 "Install review",
// PLUGINS §4). The words come from the scope, already cleaned.

import { sentence, type Words } from "../../i18n";
import { formatSize } from "../../jobs/format";
import type { CapabilityView, PluginExtension } from "../wire";

const list = (items: readonly string[]) => new Intl.ListFormat("en", { type: "conjunction" }).format(items);

const FROM_FIELDS = "servers you enter in its settings";

/** Who a network or socket grant may reach: its hosts, and those its `url` fields add. */
function reached(capability: CapabilityView, hosts: readonly string[]): string {
  const fromFields = capability.scope.isFromFields === true ? [FROM_FIELDS] : [];
  return list([...hosts, ...fromFields]);
}

function network(capability: CapabilityView): string {
  const scope = capability.scope;
  if (scope.isAnyHost === true) {
    return "Connect to any website";
  }
  const hosts = scope.hosts ?? [];
  if (scope.isLocal === true) {
    return `Connect to devices on your network: ${reached(capability, hosts)}`;
  }
  return hosts.length === 0 && scope.isFromFields === true ? `Connect to ${FROM_FIELDS}` : `Connect to ${reached(capability, hosts)}`;
}

/** Each host with each port, as an address names them. */
function sockets(capability: CapabilityView): string {
  const ports = capability.scope.ports ?? [];
  const hosts = capability.scope.hosts ?? [];
  const places = ports.length === 0 ? hosts : hosts.flatMap((host) => ports.map((port) => `${host}:${port}`));
  return `Open direct connections to ${reached(capability, places)}, bypassing your proxy`;
}

const JOBS: Readonly<Record<"read" | "write" | "control", string>> = {
  read: "See your downloads",
  write: "See, add, and label downloads",
  control: "Control and remove your downloads and speed limits",
};

const SENTENCES: Readonly<Record<CapabilityView["name"], (capability: CapabilityView) => string>> = {
  network,
  sockets,
  credentials: (capability) => `Store secrets (${list(capability.scope.keys ?? [])})${capability.scope.purpose === undefined ? "" : `: ${capability.scope.purpose}`}`,
  storage: (capability) => (capability.scope.quota === undefined ? "Store its own data" : `Store up to ${formatSize(capability.scope.quota, 1000)} of its own data`),
  "files.read": () => "Read the files of downloads it processes",
  "files.write": () => "Change the files of downloads it processes",
  "files.fs": () => "Access folders you choose",
  exec: (capability) => `Run programs on this computer: ${list(capability.scope.programs ?? [])}`,
  "engine.jobs": (capability) => JOBS[capability.scope.access ?? "read"],
  notify: () => "Show notifications",
};

export function capabilitySentence(capability: CapabilityView): string {
  return SENTENCES[capability.name](capability);
}

/** "I understand this plugin can …", naming every high-risk capability; none when there is none. */
export function understanding(capabilities: readonly CapabilityView[]): string | undefined {
  const risky = capabilities.filter((capability) => capability.risk === "high").map((capability) => lowerFirst(capabilitySentence(capability)));
  return risky.length === 0 ? undefined : `I understand this plugin can ${list(risky)}`;
}

export const lowerFirst = (text: string) => `${text.charAt(0).toLowerCase()}${text.slice(1)}`;

/** How often a scheduled task runs, in the largest whole unit. */
export function every(seconds: number): string {
  const units: readonly [number, string][] = [
    [86_400, "day"],
    [3_600, "hour"],
    [60, "minute"],
  ];
  const [size, unit] = units.find(([length]) => seconds >= length && seconds % length === 0) ?? [1, "second"];
  const count = seconds / size;
  return count === 1 ? `every ${unit}` : `every ${count} ${unit}s`;
}

const EXTENSIONS: Readonly<Record<PluginExtension["kind"], (extension: PluginExtension) => Words>> = {
  resolver: (extension) => sentence("plugins-ext-resolver", { name: extension.name }),
  protocol: (extension) => sentence("plugins-ext-protocol", { name: extension.name }),
  postProcessor: (extension) => sentence("plugins-ext-post-processor", { name: extension.name }),
  verifier: (extension) => sentence("plugins-ext-verifier", { name: extension.name }),
  signer: (extension) => sentence("plugins-ext-signer", { name: extension.name }),
  events: (extension) => sentence("plugins-ext-events", { name: extension.name }),
  notifier: (extension) => sentence("plugins-ext-notifier", { name: extension.name }),
  scheduled: (extension) => (extension.intervalSeconds === undefined ? sentence("plugins-ext-scheduled", { name: extension.name }) : sentence("plugins-ext-scheduled-every", { name: extension.name, every: every(extension.intervalSeconds) })),
  ui: () => "Actions and settings in Bitwire",
};

/** What a package adds, one line each (FEATURES §5 "Install review"); the plugin's own name is a value of it. */
export function extensionLine(extension: PluginExtension): Words {
  return EXTENSIONS[extension.kind](extension);
}
