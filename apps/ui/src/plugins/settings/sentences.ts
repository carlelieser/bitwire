// What a capability lets a plugin do, as one sentence: the install review's
// rows, the update approval's new capabilities, and the warning before a
// high-risk capability is allowed again (FEATURES §5 "Install review",
// PLUGINS §4). The words come from the scope, already cleaned.

import { message, sentence, type Words } from "../../i18n";
import { formatSize } from "../../jobs/format";
import type { CapabilityView, PluginExtension } from "../wire";

const list = (items: readonly string[]) => new Intl.ListFormat("en", { type: "conjunction" }).format(items);

const FROM_FIELDS_ID = "plugins-from-fields";

/** Who a network or socket grant may reach: its hosts, and those its `url` fields add. */
function reached(capability: CapabilityView, hosts: readonly string[]): string {
  const fromFields = capability.scope.isFromFields === true ? [message(FROM_FIELDS_ID)] : [];
  return list([...hosts, ...fromFields]);
}

function network(capability: CapabilityView): string {
  const scope = capability.scope;
  if (scope.isAnyHost === true) {
    return message("plugins-cap-network-any");
  }
  const hosts = scope.hosts ?? [];
  if (scope.isLocal === true) {
    return message("plugins-cap-network-local", { hosts: reached(capability, hosts) });
  }
  return hosts.length === 0 && scope.isFromFields === true ? message("plugins-cap-network-from-fields") : message("plugins-cap-network", { hosts: reached(capability, hosts) });
}

/** Each host with each port, as an address names them. */
function sockets(capability: CapabilityView): string {
  const ports = capability.scope.ports ?? [];
  const hosts = capability.scope.hosts ?? [];
  const places = ports.length === 0 ? hosts : hosts.flatMap((host) => ports.map((port) => `${host}:${port}`));
  return message("plugins-cap-sockets", { places: reached(capability, places) });
}

const JOBS_IDS: Readonly<Record<"read" | "write" | "control", string>> = {
  read: "plugins-jobs-read",
  write: "plugins-jobs-write",
  control: "plugins-jobs-control",
};

const SENTENCES: Readonly<Record<CapabilityView["name"], (capability: CapabilityView) => string>> = {
  network,
  sockets,
  credentials: (capability) => capability.scope.purpose === undefined ? message("plugins-cap-credentials", { keys: list(capability.scope.keys ?? []) }) : message("plugins-cap-credentials-purpose", { keys: list(capability.scope.keys ?? []), purpose: capability.scope.purpose }),
  storage: (capability) => (capability.scope.quota === undefined ? message("plugins-cap-storage") : message("plugins-cap-storage-quota", { size: formatSize(capability.scope.quota, 1000) })),
  "files.read": () => message("plugins-cap-files-read"),
  "files.write": () => message("plugins-cap-files-write"),
  "files.fs": () => message("plugins-cap-files-fs"),
  exec: (capability) => message("plugins-cap-exec", { programs: list(capability.scope.programs ?? []) }),
  "engine.jobs": (capability) => message(JOBS_IDS[capability.scope.access ?? "read"]),
  notify: () => message("plugins-cap-notify"),
};

export function capabilitySentence(capability: CapabilityView): string {
  return SENTENCES[capability.name](capability);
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
  ui: () => message("plugins-ext-ui"),
};

/** What a package adds, one line each; the plugin's own name is a value of it. */
export function extensionLine(extension: PluginExtension): Words {
  return EXTENSIONS[extension.kind](extension);
}
