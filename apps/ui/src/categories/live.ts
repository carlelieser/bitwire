// The one live list of categories (`categories.builtin` and `categories.user`),
// read from the settings and kept current from `settings.changed` and
// `events.resync`.

import { type Accessor, createSignal, onCleanup } from "solid-js";

import type { EngineApi, ResyncEvent, SettingsChangedEvent } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { categoriesOf, FALLBACK_CATEGORIES, type LiveCategories } from "./list";

/**
 * Reads once now and again on `events.resync`. A change the engine sent carries every
 * setting, so a read that was under way when one arrived is dropped, and a
 * change that is not newer than the last one seen is ignored.
 */
export function createLiveCategories(api: EngineApi, transport: EngineTransport, onFailure: (error: unknown) => void): Accessor<LiveCategories> {
  const [categories, setCategories] = createSignal<LiveCategories>(FALLBACK_CATEGORIES);
  let newest = -1;
  let current = 0;
  let isStopped = false;
  const supersede = (): number => {
    current += 1;
    return current;
  };
  const isCurrent = (attempt: number) => !isStopped && attempt === current;
  const read = () => {
    const mine = supersede();
    api.settingsGet().then(
      (settings) => {
        if (isCurrent(mine)) {
          setCategories(categoriesOf(settings));
        }
      },
      (error: unknown) => {
        if (isCurrent(mine)) {
          onFailure(error);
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
      read();
    }
  };
  onCleanup(transport.listen(receive));
  onCleanup(() => {
    isStopped = true;
  });
  read();
  return categories;
}
