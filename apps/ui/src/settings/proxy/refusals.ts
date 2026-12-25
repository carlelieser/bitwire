// The refusal the last change of the section got, and which row shows it.

import { createSignal } from "solid-js";

import type { Refusal } from "../../engine/errors";
import type { SettingsPatchParams } from "../../engine/rpc.gen";
import { type ProxyField, type ProxyRefusal, proxyRefusal } from "./refusal";

export function createRefusals(isShown: (field: ProxyField) => boolean) {
  const [refusal, setRefusal] = createSignal<ProxyRefusal>();
  let edits = 0;
  return {
    /** Taken before a change is sent, so an answer that comes after the person typed again can be told. */
    mark: () => edits,
    clear: () => setRefusal(undefined),
    /** The person is typing in `field`: a refusal of it is out of date. */
    edited: (field: ProxyField) => {
      edits += 1;
      if (refusal()?.field === field) {
        setRefusal(undefined);
      }
    },
    /** Keeps the refusal of `changes` unless the person typed since `seen`. */
    refuse: (error: unknown, changes: SettingsPatchParams, seen: number) => {
      if (edits === seen) {
        setRefusal(proxyRefusal(error, changes));
      }
    },
    /** The refusal of `field` its own row answers: one that judged no value, or a change a newer one replaced (P-157, P-161). */
    unsentOf: (field: ProxyField): Refusal | undefined => {
      const current = refusal();
      return current?.field === field && (current.canRetry || current.isSuperseded === true) ? current : undefined;
    },
    /** The text under `field`; a refusal of a row that is not shown reads under Mode, which always is. */
    problemOf: (field: ProxyField): Refusal | undefined => {
      const current = refusal();
      const isOrphan = field === "mode" && current !== undefined && !isShown(current.field);
      return current?.field === field || isOrphan ? current : undefined;
    },
  };
}
