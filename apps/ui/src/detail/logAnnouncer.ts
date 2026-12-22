// What a screen reader hears of new log entries: filtered once as they
// arrive, and at most one announcement every ANNOUNCE_MS.

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

import type { LogEntryView, LogLevel } from "../engine/rpc.gen";
import { announcement, filterLevels } from "./logModel";
import { describe, UNKNOWN_EVENT, type Wording } from "./logWording";

export const ANNOUNCE_MS = 2_000;

/**
 * Announces the entries `added` brings, at the levels shown when they arrive;
 * entries of a kind this version does not know are not announced. Entries
 * that arrive within ANNOUNCE_MS of an announcement wait and are announced
 * together: their count and the latest one.
 */
export function createAnnouncer(added: Accessor<readonly LogEntryView[]>, shown: Accessor<ReadonlySet<LogLevel>>, wording: Accessor<Wording>) {
  const [text, setText] = createSignal("");
  let waiting: LogEntryView[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  const announce = () => {
    timer = undefined;
    if (waiting.length === 0) {
      return;
    }
    setText(announcement(waiting, wording()));
    waiting = [];
    timer = setTimeout(announce, ANNOUNCE_MS);
  };
  const clear = () => {
    clearTimeout(timer);
    timer = undefined;
    waiting = [];
    setText("");
  };
  createEffect(
    on(
      added,
      (entries) => {
        const current = wording();
        const heard = filterLevels(entries, shown()).filter((entry) => describe(entry, current) !== UNKNOWN_EVENT);
        waiting = [...waiting, ...heard];
        if (heard.length > 0 && timer === undefined) {
          announce();
        }
      },
      { defer: true },
    ),
  );
  onCleanup(() => clearTimeout(timer));
  return { text, clear };
}
