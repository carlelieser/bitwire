// The window's words for a refused `proxy.*` change, from the refusal's
// `data.field` and what the change held, never from the engine's message
// (P-109). A refusal that is about no field of the section reads as the
// section's generic one, with the engine's reason and no setting key.

import { engineData, reasonOf, type Refusal, refusalOf } from "../../engine/errors";
import { lockedRefusal } from "../../engine/locked";
import type { SettingsPatchParams } from "../../engine/rpc.gen";
import { message, sentence, type Words } from "../../i18n";
import { withoutKeys } from "../settingKeys";

/** The rows of the section a refusal can land under. */
export type ProxyField = "mode" | "type" | "host" | "port" | "remoteDns" | "bypass";

export interface ProxyRefusal extends Refusal {
  field: ProxyField;
  /** Every row the refused change was made in, each with the reason worded for it (P-165). */
  texts: Partial<Record<ProxyField, Words>>;
}

/** A refusal worded for its row, before it is typed by what failed. */
interface Worded {
  field: ProxyField;
  text: Words;
}

/** The row each key of the section belongs to. */
const FIELD_OF: Readonly<Record<string, ProxyField>> = {
  "proxy.mode": "mode",
  "proxy.manual.type": "type",
  "proxy.manual.host": "host",
  "proxy.manual.port": "port",
  "proxy.remote_dns": "remoteDns",
  "proxy.bypass": "bypass",
};

/** The label each row has in the catalogue, read when a refusal is worded. */
const LABEL_IDS: Readonly<Record<ProxyField, string>> = {
  mode: "settings-proxy-mode",
  type: "settings-proxy-type",
  host: "settings-proxy-host",
  port: "settings-proxy-port",
  remoteDns: "settings-proxy-remote-dns",
  bypass: "settings-proxy-bypass",
};

/** The row of the first key the change held. */
function fieldOfChange(changes: SettingsPatchParams): ProxyField {
  const key = Object.keys(changes).find((name) => name in FIELD_OF);
  return FIELD_OF[key ?? "proxy.mode"] ?? "mode";
}

/** The engine's reason with the keys it names worded as Settings words them, so the window shows none. */
function reasonWithoutKeys(error: unknown): string {
  return withoutKeys(reasonOf(error));
}

function generic(error: unknown, field: ProxyField): Worded {
  const setting = message(LABEL_IDS[field]);
  return { field, text: sentence("settings-save-refused", { setting, reason: reasonWithoutKeys(error) }) };
}

/** A port refusal: the engine names the port field both for a port that is missing and for one on the blocked-port list, and only a change that held a port can have the second. */
function portRefusal(changes: SettingsPatchParams): Worded {
  const isBlocked = "proxy.manual.port" in changes;
  return { field: "port", text: message(isBlocked ? "settings-proxy-port-blocked" : "settings-proxy-port-invalid") };
}

const hostRefusal = (): Worded => ({ field: "host", text: message("settings-proxy-host-invalid") });

/** Why the engine refused `changes`, worded for the row it is about, and typed by what failed. */
export function proxyRefusal(error: unknown, changes: SettingsPatchParams): ProxyRefusal {
  const worded = wordedRefusal(error, changes);
  const own = (row: ProxyField): [ProxyField, Words] => [row, row === worded.field ? worded.text : generic(error, row).text];
  const texts = Object.fromEntries(rowsOf(worded.field, changes).map(own));
  return { field: worded.field, texts, ...refusalOf(error, worded.text) };
}

const HELD_ROWS: readonly ProxyField[] = ["type", "remoteDns"];

/** A Type and a Resolve DNS held together go out as one change, and each row shows why it was refused. */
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
