// Which places a `url` settings field with `grant` would add to the
// plugin's grant (PLUGINS §4 "User-chosen hosts"): the engine adds exactly
// these when the settings are saved, so the client asks about the same ones
// (cases in api/plugin-ui-cases.json). `network` reaches a host, `sockets`
// a host on a port.

import type { CapabilityView } from "./wire";

export type GrantName = "network" | "sockets";

/** A host in Punycode, never with a user name or password, and the port a socket grant needs. */
export interface Place {
  grant: GrantName;
  host: string;
  port?: number;
}

/** A `url` field's grant and the address the person entered. */
export interface GrantedAddress {
  grant: GrantName;
  url: string;
}

/** Ports of the schemes that have one; an address of any other scheme names its port, or adds no socket place. */
const DEFAULT_PORTS: ReadonlyMap<string, number> = new Map([
  ["http:", 80],
  ["https:", 443],
  ["ws:", 80],
  ["wss:", 443],
]);

/** Schemes whose host the URL parser already puts in Punycode and lower case. */
const SPECIAL_SCHEMES: ReadonlySet<string> = new Set(["http:", "https:", "ws:", "wss:", "ftp:"]);

function decoded(host: string): string | undefined {
  try {
    return decodeURIComponent(host);
  } catch (error: unknown) {
    if (error instanceof URIError) {
      return undefined;
    }
    throw error;
  }
}

/**
 * The host as a grant names it, whatever the scheme: Punycode, lower case,
 * without one trailing dot. Only `http`-like schemes have their host read
 * that way by the URL parser; for `tcp`, `udp`, `irc`, or `ssh` it is read
 * here as a web address's host would be.
 */
export function grantedHost(url: URL): string | undefined {
  const raw = SPECIAL_SCHEMES.has(url.protocol) ? url.hostname : decoded(url.hostname);
  const asWeb = raw === undefined || raw === "" ? undefined : `http://${raw}/`;
  const host = asWeb !== undefined && URL.canParse(asWeb) ? new URL(asWeb).hostname : "";
  const bare = host.endsWith(".") ? host.slice(0, -1) : host;
  return bare === "" ? undefined : bare;
}

/** The port a socket grant takes: the address's own, else its scheme's; `undefined` when it has neither. */
export function grantedPort(url: URL): number | undefined {
  return url.port === "" ? DEFAULT_PORTS.get(url.protocol) : Number(url.port);
}

/** The place an address adds; none when it has no host, or for a socket grant no port. */
export function placeOf(address: GrantedAddress): Place | undefined {
  if (!URL.canParse(address.url)) {
    return undefined;
  }
  const url = new URL(address.url);
  const host = grantedHost(url);
  if (host === undefined) {
    return undefined;
  }
  if (address.grant === "network") {
    return { grant: "network", host };
  }
  const port = grantedPort(url);
  return port === undefined ? undefined : { grant: "sockets", host, port };
}

/** `*` is any host; `*.example.com` any host under it, not `example.com` itself. */
export function hostMatches(pattern: string, host: string): boolean {
  const wanted = pattern.toLowerCase();
  if (wanted === "*") {
    return true;
  }
  return wanted.startsWith("*.") ? host.endsWith(wanted.slice(1)) : wanted === host;
}

function isPortGranted(ports: readonly number[] | undefined, port: number | undefined): boolean {
  return ports === undefined || (port !== undefined && ports.includes(port));
}

/** Whether the plugin's capability already reaches the place, by its hosts or the hosts its fields added. */
export function isGranted(place: Place, capability: CapabilityView | undefined): boolean {
  const scope = capability?.scope;
  if (scope === undefined || capability?.state === "unavailable") {
    return false;
  }
  if (place.grant === "network" && scope.isAnyHost === true) {
    return true;
  }
  const byHosts = (scope.hosts ?? []).some((pattern) => hostMatches(pattern, place.host)) && (place.grant === "network" || isPortGranted(scope.ports, place.port));
  const byFields = (scope.fieldHosts ?? []).some((entry) => entry.host.toLowerCase() === place.host && (place.grant === "network" || entry.port === place.port));
  return byHosts || byFields;
}

const keyOf = (place: Place) => `${place.grant} ${place.host} ${place.port ?? ""}`;

/** The places saving would add, each once, in the fields' order. */
export function newPlaces(addresses: readonly GrantedAddress[], capabilities: readonly CapabilityView[]): Place[] {
  const found = new Map<string, Place>();
  for (const place of addresses.flatMap((address) => placeOf(address) ?? [])) {
    const capability = capabilities.find((each) => each.name === place.grant);
    if (!isGranted(place, capability)) {
      found.set(keyOf(place), place);
    }
  }
  return [...found.values()];
}

/** A place as the confirmation names it: the host, and the port of a socket grant. */
export const shownPlace = (place: Place) => (place.port === undefined ? place.host : `${place.host}:${place.port}`);
