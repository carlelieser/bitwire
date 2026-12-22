// The one live list of categories (`categories.builtin` and `categories.user`),
// read from the settings and kept current from `settings.changed` and
// `events.resync`.

import { type Accessor, createSignal, onCleanup } from "solid-js";

import { createBackoff } from "../detail/retry";
import type { EngineApi, ResyncEvent, SettingsChangedEvent } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { categoriesOf, FALLBACK_CATEGORIES, type LiveCategories } from "./list";

/**
 * Reads once now, again after a failed read (on the detail pane's backoff),
 * and again on `events.resync`. A change the engine sent carries every
 * setting, so a read that was under way when one arrived is dropped, and a
 * change that is not newer than the last one seen is ignored.
 */
export function createLiveCategories(api: EngineApi, transport: EngineTransport, onFailure: (error: unknown) => void): Accessor<LiveCategories> {
  const [categories, setCategories] = createSignal<LiveCategories>(FALLBACK_CATEGORIES);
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
        }
      },
      (error: unknown) => {
        if (isCurrent(mine)) {
          onFailure(error);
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
      }
    } else if (notification.method === "events.resync") {
      newest = (notification.params as ResyncEvent).seq;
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
  return categories;
}
