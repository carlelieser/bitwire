// Capability phrases keep what the plugin declared (purpose, programs, hosts)
// as separate values, so each gets its own direction run.

import { message, Sentence, sentenceWith, type Words } from "../../i18n";
import type { CapabilityView } from "../wire";
import { capabilitySentence, lowerFirst } from "./sentences";

const partsOf = (words: Words) => (typeof words === "string" ? [{ text: words, isValue: false }] : words.parts);

function listOf(items: readonly Words[]): Words {
  const marks = items.map((_each, index) => `\uE000${index}\uE001`);
  const shown = new Intl.ListFormat("en", { type: "conjunction" }).formatToParts(marks);
  let next = 0;
  return new Sentence(shown.flatMap((part) => (part.type === "element" ? partsOf(items[next++] ?? "") : [{ text: part.value, isValue: false }])));
}

const declared = (values: readonly string[], extra: readonly string[] = []): Words =>
  listOf([...values.map((text) => new Sentence([{ text, isValue: true }])), ...extra]);

function reach(capability: CapabilityView, places: readonly string[]): Words {
  return declared(places, capability.scope.isFromFields === true ? [message("plugins-cap-from-fields")] : []);
}

function network(capability: CapabilityView): Words {
  const scope = capability.scope;
  const hosts = scope.hosts ?? [];
  if (scope.isAnyHost === true) {
    return message("plugins-cap-network-any");
  }
  if (scope.isLocal === true) {
    return sentenceWith("plugins-cap-network-local", { hosts: reach(capability, hosts) });
  }
  return hosts.length === 0 && scope.isFromFields === true ? message("plugins-cap-network-from-fields") : sentenceWith("plugins-cap-network", { hosts: reach(capability, hosts) });
}

function sockets(capability: CapabilityView): Words {
  const ports = capability.scope.ports ?? [];
  const hosts = capability.scope.hosts ?? [];
  const places = ports.length === 0 ? hosts : hosts.flatMap((host) => ports.map((port) => `${host}:${port}`));
  return sentenceWith("plugins-cap-sockets", { places: reach(capability, places) });
}

function credentials(capability: CapabilityView): Words {
  const keys = declared(capability.scope.keys ?? []);
  const purpose = capability.scope.purpose;
  return purpose === undefined ? sentenceWith("plugins-cap-credentials", { keys }) : sentenceWith("plugins-cap-credentials-purpose", { keys, purpose });
}

export function capabilityWords(capability: CapabilityView): Words {
  switch (capability.name) {
    case "network":
      return network(capability);
    case "sockets":
      return sockets(capability);
    case "credentials":
      return credentials(capability);
    case "exec":
      return sentenceWith("plugins-cap-exec", { programs: declared(capability.scope.programs ?? []) });
    default:
      return capabilitySentence(capability);
  }
}

function lowerFirstWords(words: Words): Words {
  if (typeof words === "string") {
    return lowerFirst(words);
  }
  const [first, ...rest] = words.parts;
  return first === undefined || first.isValue ? words : new Sentence([{ text: lowerFirst(first.text), isValue: false }, ...rest]);
}

const lowered = (capability: CapabilityView) => lowerFirstWords(capabilityWords(capability));

const risky = (capabilities: readonly CapabilityView[]) => capabilities.filter((capability) => capability.risk === "high").map(lowered);

export const allowTitle = (plugin: string, capability: CapabilityView): Words => sentenceWith("plugins-allow-title", { plugin, capability: lowered(capability) });

export const allowWarning = (plugin: string, capability: CapabilityView): Words => sentenceWith("plugins-allow-high-risk", { plugin, capability: lowered(capability) });

export const consentWarning = (plugin: string, capabilities: readonly CapabilityView[]): Words => sentenceWith("plugins-consent-high-risk", { plugin, capability: listOf(risky(capabilities)) });

export function understandingWords(capabilities: readonly CapabilityView[]): Words | undefined {
  const names = risky(capabilities);
  return names.length === 0 ? undefined : sentenceWith("plugins-understand", { capabilities: listOf(names) });
}
