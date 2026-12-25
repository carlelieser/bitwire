// The fake engine's refusals, with the codes, data, and wording the real
// engine sends (ARCHITECTURE §9.3).

import { EngineError } from "../engine/errors";
import type { ErrorData, ErrorKind, FolderRule, SettingLayer } from "../engine/rpc.gen";

const CODES: Record<ErrorKind, number> = {
  parse_error: -32700,
  invalid_request: -32600,
  method_not_found: -32601,
  invalid_params: -32602,
  internal: -32603,
  unauthorized: 1001,
  forbidden: 1002,
  version_unsupported: 1003,
  not_found: 1101,
  invalid_state: 1102,
  duplicate: 1103,
  invalid_input: 1104,
  unsupported_locator: 1201,
  storage: 1301,
  plugin: 1401,
  capability_denied: 1402,
  busy: 1501,
  superseded: 1502,
  connections_in_use: 1503,
  host_busy: 1504,
};

export function refused(data: ErrorData, message: string): EngineError {
  return new EngineError({ code: CODES[data.kind], message, data });
}

/** A setting the engine will not take, as `invalid(key, reason)` words it: the key, then why. */
export function settingRefused(key: string, reason: string): EngineError {
  return refused({ kind: "invalid_input" }, `${key} ${reason}`);
}

/** The folders the fake engine refuses, chosen by words in the path, with the rule each breaks and the reason the engine words it. */
export const FOLDER_REFUSALS: readonly (readonly [string, FolderRule["name"], string])[] = [
  ["missing", "notFound", "is not an existing folder"],
  ["a-file", "notADirectory", "is not a folder"],
  ["read-only", "notWritable", "is not writable"],
];

/** Whether `folder` is a full path on any system the fake engine stands in for. */
export function isFullFolder(folder: string): boolean {
  return /^(\/|[A-Za-z]:[\\/])/.test(folder);
}

/** The rule and reason of the folder the fake engine refuses, or `undefined` when it takes it: not a full path, or one the words above choose. */
export function folderBroken(folder: string | undefined): { rule: FolderRule; reason: string } | undefined {
  if (folder === undefined) {
    return undefined;
  }
  if (!isFullFolder(folder)) {
    return { rule: { name: "notAbsolute" }, reason: "is not an absolute path" };
  }
  const found = FOLDER_REFUSALS.find(([word]) => folder.includes(word));
  return found === undefined ? undefined : { rule: { name: found[1] } as FolderRule, reason: found[2] };
}

/** A key a variable, a flag, or the policy fixes, so a change is refused. */
export function settingLocked(key: string, layer: SettingLayer, origin: string): EngineError {
  return refused({ kind: "invalid_input", locked: { key, layer } }, `${key} is set by ${origin}, which takes precedence`);
}
