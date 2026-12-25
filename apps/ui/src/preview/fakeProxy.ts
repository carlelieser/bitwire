// The fake engine's `proxy.*` keys, refused as the real one refuses them
// (ARCHITECTURE §12.3, P-117): the key that is wrong is named in `data.field`
// where the engine names one, and a bypass entry by its place, never by what
// it holds.

import type { SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import { isBypassEntry, proxyHost } from "../settings/proxy/check";
import { refused, settingRefused } from "./refusals";

const MAX_BYPASS_ENTRIES = 256;

/** The Fetch standard's list of ports the engine will not use, as `bw-core`'s `BLOCKED_PORTS`. */
const BLOCKED_PORTS: ReadonlySet<number> = new Set([
  0, 1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102, 103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465, 512,
  513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993, 995, 1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668, 6669, 6679,
  6697, 10080,
]);

function conflict(field: "proxy.manual.host" | "proxy.manual.port") {
  return refused({ kind: "invalid_input", field }, `proxy.mode is manual without ${field}`);
}

function checkHost(host: string | null | undefined): void {
  if (host !== null && host !== undefined && "problem" in proxyHost(host)) {
    throw settingRefused("proxy.manual.host", "is not a host name or IP address");
  }
}

function checkPort(port: number | null | undefined): void {
  if (port === null || port === undefined) {
    return;
  }
  if (!Number.isInteger(port) || port < 1 || port > 65_535) {
    const message = "proxy.manual.port must be a whole number from 1 to 65535";
    throw refused(
      {
        kind: "invalid_input",
        allowed: { name: "wholeNumber", min: 1, max: 65_535 },
        path: "proxy.manual.port",
      },
      message,
    );
  }
  if (BLOCKED_PORTS.has(port)) {
    throw refused({ kind: "invalid_input", field: "proxy.manual.port" }, "proxy.manual.port is on the blocked-port list");
  }
}

function checkBypass(entries: readonly string[] | undefined): void {
  if (entries === undefined) {
    return;
  }
  if (entries.length > MAX_BYPASS_ENTRIES) {
    throw settingRefused("proxy.bypass", `has more than ${MAX_BYPASS_ENTRIES} entries`);
  }
  const place = entries.findIndex((entry) => !isBypassEntry(entry));
  if (place >= 0) {
    throw settingRefused("proxy.bypass", `entry ${place + 1} is not a host, a *.domain, an address, or an address range`);
  }
}

/** Refuses a patch the engine would, `view` being the settings before it: a bad value, or Manual without a host or a port. */
export function checkProxyPatch(params: SettingsPatchParams, view: SettingsView): void {
  checkHost(params["proxy.manual.host"]);
  checkPort(params["proxy.manual.port"]);
  checkBypass(params["proxy.bypass"]);
  const mode = params["proxy.mode"] ?? view["proxy.mode"];
  const host = "proxy.manual.host" in params ? params["proxy.manual.host"] : view["proxy.manual.host"];
  const port = "proxy.manual.port" in params ? params["proxy.manual.port"] : view["proxy.manual.port"];
  if (mode === "manual" && (host === undefined || host === null)) {
    throw conflict("proxy.manual.host");
  }
  if (mode === "manual" && (port === undefined || port === null)) {
    throw conflict("proxy.manual.port");
  }
}
