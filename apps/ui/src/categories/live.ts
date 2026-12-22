// The person's categories (`categories.user`), read from the settings and
// kept current from `settings.changed`.

import { createSignal, onCleanup } from "solid-js";

import type { CategorySetting, EngineApi, SettingsChangedEvent } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";

/** `null` until the first read. */
export function createUserCategories(api: EngineApi, transport: EngineTransport, onFailure: (error: unknown) => void) {
  const [categories, setCategories] = createSignal<readonly CategorySetting[] | null>(null);
  const load = () => {
    api.settingsGet().then((settings) => setCategories(settings["categories.user"]), onFailure);
  };
  const receive = (notification: EngineNotification) => {
    if (notification.method === "settings.changed") {
      setCategories((notification.params as SettingsChangedEvent).settings["categories.user"]);
    } else if (notification.method === "events.resync") {
      load();
    }
  };
  onCleanup(transport.listen(receive));
  load();
  return categories;
}
