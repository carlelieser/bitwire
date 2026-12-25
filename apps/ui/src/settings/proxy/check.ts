// What the proxy fields accept before they are sent. The engine checks every
// value again and has the last word (ARCHITECTURE §12.3 "Proxies").

import { message } from "../../i18n";
import type { Checked } from "../values";

const MAX_HOST_BYTES = 253;
export const MAX_BYPASS_ENTRIES = 256;
const LOWEST_PORT = 1;
const HIGHEST_PORT = 65_535;

/** Characters that make the text more than a host: a scheme, port, path, query, or user. */
const NOT_IN_A_HOST = /[:/?#@\s]/;
/** Labels of letters (any script), digits, `-` and `_`. */
const NAME = /^[\p{L}\p{N}_-]+(\.[\p{L}\p{N}_-]+)*$/u;
const IPV4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;

function isIpv4(text: string): boolean {
  const parts = IPV4.exec(text)?.slice(1).map(Number);
  return parts !== undefined && parts.every((part) => part <= 255);
}

/** An IPv6 address, with or without brackets. */
function isIpv6(text: string): boolean {
  const bare = text.startsWith("[") && text.endsWith("]") ? text.slice(1, -1) : text;
  return bare.includes(":") && /^[0-9a-f:.]+$/i.test(bare) && URL.canParse(`http://[${bare}]/`);
}

/** A name of plain labels; one that ends in a number is an address to a resolver, so only a whole IPv4 address may. */
function isName(text: string): boolean {
  const lastLabel = text.split(".").at(-1) ?? "";
  const isNumeric = /^\d+$/.test(lastLabel);
  return text.length <= MAX_HOST_BYTES && NAME.test(text) && !isNumeric;
}

function isHost(text: string): boolean {
  return isIpv4(text) || isIpv6(text) || (!NOT_IN_A_HOST.test(text) && isName(text));
}

/** The proxy's host as typed, or why the text is not one. */
export function proxyHost(text: string): Checked<string> {
  const host = text.trim();
  return isHost(host) ? { value: host } : { problem: message("settings-proxy-host-invalid") };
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
  const isLength = /^\d{1,3}$/.test(length);
  const most = isIpv4(network) ? 32 : 128;
  return rest.length === 0 && isLength && (isIpv4(network) || isIpv6(network)) && Number(length) <= most && !network.startsWith("[");
}

/** One bypass line: a host, `*.domain` or `.domain`, an address, or an address range. */
function isBypassEntry(text: string): boolean {
  if (text.includes("/")) {
    return isRange(text);
  }
  if (isIpv4(text) || isIpv6(text)) {
    return true;
  }
  const withoutPrefix = text.replace(/^(\*\.|\.)/, "");
  return isName(withoutPrefix.replace(/\.$/, ""));
}

/** The entries of the text, one per line, without blank lines; or the first line that is none of the four forms, counted from 1, or that there are too many. */
export function bypassEntries(text: string): Checked<string[]> {
  const lines = text.split(/\r?\n/).map((line) => line.trim());
  const bad = lines.findIndex((line) => line !== "" && !isBypassEntry(line));
  if (bad >= 0) {
    return { problem: message("settings-proxy-bypass-invalid", { line: bad + 1 }) };
  }
  const entries = lines.filter((line) => line !== "");
  return entries.length > MAX_BYPASS_ENTRIES ? { problem: message("settings-proxy-bypass-too-many") } : { value: entries };
}
