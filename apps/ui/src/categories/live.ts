// The one live list of categories (`categories.builtin` and `categories.user`)
// and how downloads are sorted into folders (`storage.sort_by_category`,
// `storage.default_dir`), read from the settings and kept current from
// `settings.changed` and `events.resync`. A window makes one and gives it to
// everything that shows categories.

import { type Accessor, createSignal, onCleanup } from "solid-js";

import { createBackoff } from "../detail/retry";
import { reasonOf } from "../engine/errors";
import type { LoadReport } from "../engine/loadFailures";
import type { EngineApi, ResyncEvent, SettingsChangedEvent } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { categoriesOf, FALLBACK_CATEGORIES, type LiveCategories } from "./list";

/**
 * Reads once now, again after a failed read (on the detail pane's backoff),
 * and again on `events.resync`. A change the engine sent carries every
 * setting, so a read that was under way when one arrived is dropped, and a
 * change that is not newer than the last one seen is ignored.
 */
export function createLiveCategories(api: EngineApi, transport: EngineTransport, report?: LoadReport): { categories: Accessor<LiveCategories>; retention: Accessor<string | undefined> } {
  const [categories, setCategories] = createSignal<LiveCategories>(FALLBACK_CATEGORIES);
  const [retention, setRetention] = createSignal<string | undefined>(undefined);
  let newest = -1;
  let current = 0;
  let isStopped = false;
  let nextRetry = createBackoff();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const supersede = (): number => {
    clearTimeout(timer);
    current += 1;
    return current;
  };
  const isCurrent = (attempt: number) => !isStopped && attempt === current;
  const read = () => {
    const mine = supersede();
    api.settingsGet().then(
      (settings) => {
        if (isCurrent(mine)) {
          nextRetry = createBackoff();
          setCategories(categoriesOf(settings));
          setRetention(settings["history.retention"]);
          report?.recovered();
        }
      },
      (error: unknown) => {
        if (isCurrent(mine)) {
          report?.failed(error);
          setCategories((last) => (last.isLoaded ? last : { ...last, failure: reasonOf(error) }));
          timer = setTimeout(read, nextRetry());
        }
      },
    );
  };
  const receive = (notification: EngineNotification) => {
    if (notification.method === "settings.changed") {
      const event = notification.params as SettingsChangedEvent;
      if (event.seq > newest) {
        newest = event.seq;
        supersede();
        setCategories(categoriesOf(event.settings));
        setRetention(event.settings["history.retention"]);
        report?.recovered();
      }
    } else if (notification.method === "events.resync") {
      // A resync with no number starts the count again, never leaves it unset (#437).
      newest = (notification.params as Partial<ResyncEvent> | undefined)?.seq ?? 0;
      nextRetry = createBackoff();
      read();
    }
  };
  onCleanup(transport.listen(receive));
  onCleanup(() => {
    isStopped = true;
    clearTimeout(timer);
  });
  read();
  return { categories, retention };
}
