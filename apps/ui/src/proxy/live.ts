// The window's one live copy of the proxy settings, read from `settings.get`
// and kept current from `settings.changed`. A window makes one and gives it to
// everything that needs to know the proxy mode, such as a job's 403 sentence.

import { type Accessor, createSignal, onCleanup } from "solid-js";

import { createBackoff } from "../detail/retry";
import type { EngineApi, ResyncEvent, SettingsChangedEvent } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { type ProxyKeys, proxyKeysOf } from "./keys";

/**
 * Reads once now, again after a failed read (on the detail pane's backoff),
 * and again on `events.resync`, which the transport sends after a reconnect
 * with no sequence number. A change carries every setting, so a read that was
 * under way when one arrived is dropped, and a change that is not newer than
 * the last one seen is ignored; a resync without a number starts the count again.
 * Until a read answers the value is `undefined`.
 */
export function createLiveProxy(api: EngineApi, transport: EngineTransport): Accessor<ProxyKeys | undefined> {
  const [keys, setKeys] = createSignal<ProxyKeys>();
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
  const read = () => {
    const mine = supersede();
    const isCurrent = () => !isStopped && mine === current;
    api.settingsGet().then(
      (settings) => {
        if (isCurrent()) {
          nextRetry = createBackoff();
          setKeys(proxyKeysOf(settings));
        }
      },
      () => {
        if (isCurrent()) {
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
        setKeys(proxyKeysOf(event.settings));
      }
    } else if (notification.method === "events.resync") {
      const { seq } = notification.params as Partial<ResyncEvent>;
      newest = typeof seq === "number" ? seq : -1;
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
  return keys;
}
