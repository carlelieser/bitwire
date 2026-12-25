// The refusal the last change of the section got, and which rows show it.

import { createSignal } from "solid-js";

import type { Refusal } from "../../engine/errors";
import type { SettingsPatchParams } from "../../engine/rpc.gen";
import { type ProxyField, type ProxyRefusal, proxyRefusal } from "./refusal";

export function createRefusals(isShown: (field: ProxyField) => boolean) {
  const [refusal, setRefusal] = createSignal<ProxyRefusal>();
  /** The rows still showing the refusal: each leaves it when the person changes that row. */
  const [rows, setRows] = createSignal<ProxyField[]>([]);
  const clear = () => (setRefusal(undefined), setRows([]));
  let edits = 0;
  return {
    /** Taken before a change is sent, so an answer that comes after the person typed again can be told. */
    mark: () => edits,
    clear,
    /** The person is typing in `field`: a refusal of it is out of date. */
    edited: (field: ProxyField) => {
      edits += 1;
      if (!rows().includes(field)) {
        return;
      }
      const left = rows().filter((row) => row !== field);
      left.length === 0 ? clear() : setRows(left);
    },
    /** Keeps the refusal of `changes` unless the person typed since `seen`. */
    refuse: (error: unknown, changes: SettingsPatchParams, seen: number) => {
      if (edits === seen) {
        const next = proxyRefusal(error, changes);
        setRefusal(next);
        setRows(Object.keys(next.texts) as ProxyField[]);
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
      if (current === undefined || !(rows().includes(field) || isOrphan)) {
        return undefined;
      }
      const own = current.texts[field];
      return own === undefined || current.isUnknown ? current : { ...current, text: own };
    },
  };
}
