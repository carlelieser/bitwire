// Worded from the refusal's `data.field` and what the change held, never the
// engine's message. A refusal about no field of the section reads as the
// section's generic one, with the engine's reason and no setting key.

import { engineData, reasonOf, type Refusal, refusalOf } from "../../engine/errors";
import { lockedRefusal } from "../../engine/locked";
import type { SettingsPatchParams } from "../../engine/rpc.gen";
import { message, sentence, type Words } from "../../i18n";
import { withoutKeys } from "../settingKeys";

export type ProxyField = "mode" | "type" | "host" | "port" | "remoteDns" | "bypass";

export interface ProxyRefusal extends Refusal {
  field: ProxyField;
  texts: Partial<Record<ProxyField, Words>>;
}

interface Worded {
  field: ProxyField;
  text: Words;
}

const FIELD_OF: Readonly<Record<string, ProxyField>> = {
  "proxy.mode": "mode",
  "proxy.manual.type": "type",
  "proxy.manual.host": "host",
  "proxy.manual.port": "port",
  "proxy.remote_dns": "remoteDns",
  "proxy.bypass": "bypass",
};

/** Read when a refusal is worded: the window's language is set just before the first render. */
const LABEL_IDS: Readonly<Record<ProxyField, string>> = {
  mode: "settings-proxy-mode",
  type: "settings-proxy-type",
  host: "settings-proxy-host",
  port: "settings-proxy-port",
  remoteDns: "settings-proxy-remote-dns",
  bypass: "settings-proxy-bypass",
};

function fieldOfChange(changes: SettingsPatchParams): ProxyField {
  const key = Object.keys(changes).find((name) => name in FIELD_OF);
  return FIELD_OF[key ?? "proxy.mode"] ?? "mode";
}

function reasonWithoutKeys(error: unknown): string {
  return withoutKeys(reasonOf(error));
}

function generic(error: unknown, field: ProxyField): Worded {
  const setting = message(LABEL_IDS[field]);
  return { field, text: sentence("settings-save-refused", { setting, reason: reasonWithoutKeys(error) }) };
}

/** The engine names the port field both for a missing port and for one on the blocked-port list; only a change that held a port can have the second. */
function portRefusal(changes: SettingsPatchParams): Worded {
  const isBlocked = "proxy.manual.port" in changes;
  return { field: "port", text: message(isBlocked ? "settings-proxy-port-blocked" : "settings-proxy-port-invalid") };
}

const hostRefusal = (): Worded => ({ field: "host", text: message("settings-proxy-host-invalid") });

export function proxyRefusal(error: unknown, changes: SettingsPatchParams): ProxyRefusal {
  const worded = wordedRefusal(error, changes);
  const own = (row: ProxyField): [ProxyField, Words] => [row, row === worded.field ? worded.text : generic(error, row).text];
  const texts = Object.fromEntries(rowsOf(worded.field, changes).map(own));
  return { field: worded.field, texts, ...refusalOf(error, worded.text) };
}

const HELD_ROWS: readonly ProxyField[] = ["type", "remoteDns"];

/** A Type and a Resolve DNS held together go out as one change, so each row shows why it was refused. */
function rowsOf(field: ProxyField, changes: SettingsPatchParams): ProxyField[] {
  if (!HELD_ROWS.includes(field)) {
    return [field];
  }
  const held = Object.keys(changes).map((key) => FIELD_OF[key]);
  return HELD_ROWS.filter((row) => held.includes(row));
}

function wordedRefusal(error: unknown, changes: SettingsPatchParams): Worded {
  const data = engineData(error);
  const locked = lockedRefusal(error);
  if (locked !== undefined) {
    return { field: fieldOfChange(changes), text: locked };
  }
  if (data?.field === "proxy.manual.host") {
    return hostRefusal();
  }
  if (data?.field === "proxy.manual.port") {
    return portRefusal(changes);
  }
  const isPortRange = data?.allowed?.name === "wholeNumber" && data.path === "proxy.manual.port";
  if (isPortRange) {
    return { field: "port", text: message("settings-proxy-port-invalid") };
  }
  const isOnlyHost = data?.kind === "invalid_input" && fieldOfChange(changes) === "host" && Object.keys(changes).length === 1;
  return isOnlyHost ? hostRefusal() : generic(error, fieldOfChange(changes));
}
