// Why sending a plugin form or running an action failed, told apart by the
// refusal's typed data (PLUGINS §7.5). The message is the reason alone and is
// never read for its kind.

import { engineData } from "../engine/errors";
import { pluginReason } from "./pluginText";

export type InvokeFailure =
  /** Values the fields refused, by field id, each with the engine's words. */
  | { kind: "fields"; refusals: ReadonlyMap<string, string> }
  /** The plugin's own refusal or fault. */
  | { kind: "plugin"; reason: string }
  /** The plugin lacks a capability it needed. */
  | { kind: "capability"; reason: string }
  /** The engine refused for another reason, or was not reached. */
  | { kind: "other"; reason: string };

const VALUES_PATH = "values.";

/** The failure `error` stands for; a field refusal names one of `fieldIds`, else it is an alert's. */
export function invokeFailure(error: unknown, fieldIds: readonly string[]): InvokeFailure {
  const data = engineData(error);
  const reason = pluginReason(error);
  const path = data?.path ?? "";
  const fieldId = path.startsWith(VALUES_PATH) ? path.slice(VALUES_PATH.length) : undefined;
  if (data?.kind === "invalid_input" && fieldId !== undefined && fieldIds.includes(fieldId)) {
    return { kind: "fields", refusals: new Map([[fieldId, reason]]) };
  }
  if (data?.kind === "plugin") {
    return { kind: "plugin", reason };
  }
  return data?.kind === "capability_denied" ? { kind: "capability", reason } : { kind: "other", reason };
}
