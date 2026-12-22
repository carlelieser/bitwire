// The category settings the add dialog and the job editor read: the
// categories (names, order, extensions), whether downloads are sorted into
// their folders, and the folder they are sorted in. One live copy is kept
// current from `settings.changed` and `events.resync`; a form opened
// without one reads the settings once.

import { createContext, createSignal, onCleanup, useContext } from "solid-js";

import { reasonOf } from "../engine/errors";
import type { EngineApi, SettingsChangedEvent, SettingsView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { CategoryLists } from "./match";

export interface CategorySettings {
  lists: CategoryLists;
  /** `storage.sort_by_category`. */
  isSorting: boolean;
  /** `storage.default_dir`, where a category without a folder of its own gets one. */
  downloadFolder: string;
}

function categorySettings(view: SettingsView): CategorySettings {
  return {
    lists: { builtin: view["categories.builtin"], user: view["categories.user"] },
    isSorting: view["storage.sort_by_category"],
    downloadFolder: view["storage.default_dir"],
  };
}

/**
 * The settings once read; until then, or when the read failed, `failure` says why.
 * With a transport they follow the engine: a change newer than the last applied
 * one replaces them, and a read that began before a change never overwrites it.
 */
export function createCategorySettings(api: EngineApi, transport?: EngineTransport) {
  const [settings, setSettings] = createSignal<CategorySettings | undefined>(undefined);
  const [failure, setFailure] = createSignal<string | undefined>(undefined);
  let changes = 0;
  let lastSeq = -1;
  const load = () => {
    const seen = changes;
    api.settingsGet().then(
      (view) => {
        if (seen === changes) {
          setSettings(categorySettings(view));
          setFailure(undefined);
        }
      },
      (error: unknown) => setFailure(`Bitwire couldn't read the categories: ${reasonOf(error)}`),
    );
  };
  if (transport !== undefined) {
    onCleanup(
      transport.listen((notification) => {
        if (notification.method === "events.resync") {
          load();
        } else if (notification.method === "settings.changed") {
          const event = notification.params as SettingsChangedEvent;
          if (event.seq > lastSeq) {
            lastSeq = event.seq;
            changes += 1;
            setSettings(categorySettings(event.settings));
            setFailure(undefined);
          }
        }
      }),
    );
  }
  load();
  return { settings, failure };
}

export type CategoryState = ReturnType<typeof createCategorySettings>;

const Live = createContext<CategoryState>();

/** Provides the one live copy to the forms below. */
export const LiveCategories = Live.Provider;

/** The live copy when a window provides one, else a read of its own. */
export function useCategorySettings(api: EngineApi): CategoryState {
  return useContext(Live) ?? createCategorySettings(api);
}
