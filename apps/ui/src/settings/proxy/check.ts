// What the proxy fields accept before they are sent, by the engine's own rules
// (`bw-core` `proxy/mod.rs` and `proxy/bypass.rs`), so the window never shows
// "Line n" for what the engine accepts and sends what it refuses only where
// the rule cannot be read here. The engine has the last word.

import { message, sentence } from "../../i18n";
import type { Checked } from "../values";

const MAX_HOST_BYTES = 253;
export const MAX_BYPASS_ENTRIES = 256;
const LOWEST_PORT = 1;
const HIGHEST_PORT = 65_535;

/** Characters that make the text more than a host: a scheme, port, path, query, user, or a space. */
const NOT_IN_A_HOST = /[:/?#@\\\s]/;
/** What the engine's address parser reads: four numbers, none with a leading zero. */
const IPV4 = /^(0|[1-9]\d{0,2})(\.(0|[1-9]\d{0,2})){3}$/;
const PLAIN_LABEL = /^[a-z0-9_-]+$/i;

export const isIpv4 = (text: string): boolean => IPV4.test(text) && text.split(".").every((part) => Number(part) <= 255);

export function isIpv6(text: string): boolean {
  const isMadeOfAddressCharacters = /^[0-9a-f:.]+$/i.test(text);
  return isMadeOfAddressCharacters && text.includes(":") && URL.canParse(`http://[${text}]/`);
}

const isAddress = (text: string): boolean => isIpv4(text) || isIpv6(text);

/** What the URL host parser makes of `text`: a lower-case ASCII name, an address as it normalizes, or `undefined`. A bracketed text must be a whole IPv6 address. */
function parsedHost(text: string): string | undefined {
  if (text.startsWith("[")) {
    const isWhole = text.endsWith("]") && isIpv6(text.slice(1, -1));
    return isWhole ? text.toLowerCase() : undefined;
  }
  if (text === "" || NOT_IN_A_HOST.test(text) || !URL.canParse(`http://${text}/`)) {
    return undefined;
  }
  return new URL(`http://${text}/`).hostname;
}

/** A name the engine keeps: dot-separated labels of ASCII letters, digits, `-` and `_` after IDNA, none empty, and not read as an address (`01.2.3.4` and `0x1` are addresses to the parser). */
function plainName(text: string): string | undefined {
  const host = parsedHost(text);
  if (host === undefined || host.startsWith("[") || isIpv4(host)) {
    return undefined;
  }
  return host.split(".").every((label) => PLAIN_LABEL.test(label)) ? host : undefined;
}

/** A host the proxy can be at: an address, with or without the brackets of an IPv6 one, or a name, in at most 253 bytes. */
function isProxyHost(text: string): boolean {
  if (isAddress(text)) {
    return true;
  }
  const host = parsedHost(text);
  if (host === undefined || host.length > MAX_HOST_BYTES) {
    return false;
  }
  const isAddressForm = host.startsWith("[") || isIpv4(host);
  return isAddressForm || plainName(text) !== undefined;
}

/** The proxy's host as typed, or why the text is not one. */
export function proxyHost(text: string): Checked<string> {
  const host = text.trim();
  return isProxyHost(host) ? { value: host } : { problem: message("settings-proxy-host-invalid") };
}

/** The proxy's port, or why the text is not one. */
export function proxyPort(text: string): Checked<number> {
  const trimmed = text.trim();
  const port = Number(trimmed);
  const isInRange = port >= LOWEST_PORT && port <= HIGHEST_PORT;
  return /^\d+$/.test(trimmed) && isInRange ? { value: port } : { problem: message("settings-proxy-port-invalid") };
}

function isRange(text: string): boolean {
  const [network = "", length = "", ...rest] = text.split("/");
  const most = isIpv4(network) ? 32 : 128;
  const isLength = /^\+?\d+$/.test(length) && Number(length) <= most;
  return rest.length === 0 && isAddress(network) && isLength;
}

function isBareAddress(text: string): boolean {
  const unbracketed = text.startsWith("[") && text.endsWith("]") ? text.slice(1, -1) : text;
  return isAddress(unbracketed);
}

/** One bypass line: a host, `*.domain` or `.domain`, an address, or an address range. */
export function isBypassEntry(text: string): boolean {
  if (text.includes("/")) {
    return isRange(text);
  }
  if (isBareAddress(text)) {
    return true;
  }
  const rest = text.replace(/^(\*\.|\.)/, "");
  return plainName(rest.endsWith(".") ? rest.slice(0, -1) : rest) !== undefined;
}

/** The entries of the text, one per line, without blank lines; or the first line that is none of the four forms, counted from 1, or that there are too many. */
export function bypassEntries(text: string): Checked<string[]> {
  const lines = text.split(/\r?\n/).map((line) => line.trim());
  const bad = lines.findIndex((line) => line !== "" && !isBypassEntry(line));
  if (bad >= 0) {
    return {
      problem: sentence("settings-proxy-bypass-invalid", { line: bad + 1 }),
    };
  }
  const entries = lines.filter((line) => line !== "");
  return entries.length > MAX_BYPASS_ENTRIES ? { problem: message("settings-proxy-bypass-too-many") } : { value: entries };
}
