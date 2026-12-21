// What reaches the person while they are elsewhere: the clipboard monitor's
// offers and the notifications for jobs (FEATURES F-1.2, §5 "Settings").

import { onCleanup } from "solid-js";

import { reason } from "../add/model";
import { toasts } from "../components/toasts";
import { startClipboardMonitor } from "../clipboard/monitor";
import { systemClock } from "../clipboard/clock";
import { createOfferLedger } from "../clipboard/offers";
import type { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { createEngineSettings } from "../settings/engine";
import type { ClientSettingsStore } from "../settings/client";
import type { Shell } from "../shell";
import { createClientNotifier } from "./clientNotifier";
import { presentOffer } from "./clipboardOffers";
import { jobAlerts } from "./jobAlerts";

export interface AlertsDeps {
  api: EngineApi;
  transport: EngineTransport;
  shell: Shell;
  client: ClientSettingsStore;
  isConnected: () => boolean;
  /** Whether a job already has this input. */
  isJob: (input: string) => boolean;
  /** What a paste does with this text. */
  add: (text: string) => void;
}

export function createDesktopAlerts(deps: AlertsDeps): void {
  const settings = createEngineSettings(deps.api, deps.transport, deps.isConnected);
  const notifier = createClientNotifier(deps.shell, deps.client);
  const isAway = () => !deps.shell.isAttended();
  onCleanup(deps.transport.listen(jobAlerts(notifier, isAway)));
  const view = () => settings.view();
  onCleanup(
    startClipboardMonitor({
      pasteboard: deps.shell.clipboard,
      clock: systemClock,
      isEnabled: () => view()?.["clipboard.enabled"] === true,
      extensions: () => view()?.["clipboard.extensions"] ?? [],
      isFocused: deps.shell.isAttended,
      checks: { ledger: createOfferLedger(systemClock.now), isJob: deps.isJob },
      offer: presentOffer({ notifier, isAttended: deps.shell.isAttended, add: deps.add, showWindow: deps.shell.showMainWindow }),
      onFailure: (error) => toasts.show({ message: `Bitwire can't read the clipboard: ${reason(error)}` }),
    }),
  );
}
