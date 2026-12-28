// A plugin page's **Update** (FEATURES §5 "Install review"): an update
// that asks for new capabilities opens a sheet listing only those, and
// installs on **Approve and update**.

import { createSignal, Show } from "solid-js";

import { Button, InlineAlert, Prose, Sheet } from "../../components";
import { withoutStop } from "../../engine/errors";
import { message, sentence, type Words } from "../../i18n";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { pluginReason } from "../pluginText";
import type { CapabilityView, PluginView } from "../wire";
import { CapabilityList, HighRiskConsent, isConsented } from "./CapabilityReview";

type Offer = NonNullable<PluginView["update"]>;

/** An offer as the person reviews it: the version approved is the one shown, whatever the list says later. */
interface Reviewed {
  version: string;
  capabilities: readonly CapabilityView[];
  /** The offer says it adds capabilities and lists none, or lists some and says it adds none. */
  isMismatched: boolean;
}

const newOf = (offer: Offer) => offer.newCapabilities ?? [];

/** Whether the update needs approval: it says it adds capabilities, or it lists new ones. */
export const needsReview = (offer: Offer) => offer.addsCapabilities || newOf(offer).length > 0;

const reviewedOf = (offer: Offer): Reviewed => ({ version: offer.version, capabilities: newOf(offer), isMismatched: offer.addsCapabilities !== newOf(offer).length > 0 });

/** An update that asks for new capabilities shows only those, and installs on **Approve and update**. */
function UpdateApproval(props: { plugin: PluginView; reviewed: Reviewed; onApprove: () => void; onKeep: () => void }) {
  const [isUnderstood, setUnderstood] = createSignal(false);
  const name = () => props.plugin.name;
  const canApprove = () => !props.reviewed.isMismatched && isConsented(props.reviewed.capabilities, isUnderstood());
  const footer = (
    <>
      <Button onClick={() => props.onKeep()}>{message("plugins-keep-current-version")}</Button>
      <Button variant="primary" disabled={!canApprove()} onClick={() => props.onApprove()}>
        {message("plugins-approve-and-update")}
      </Button>
    </>
  );
  return (
    <Sheet title={sentence("plugins-update-title", { plugin: name(), version: props.reviewed.version })} fromPlugin={name()} isOpen={true} width={520} onClose={() => props.onKeep()} footer={footer}>
      <div class="plugin-sheet-body">
        <p class="plugin-message">
          <Prose text={sentence("plugins-update-needs-approval", { plugin: name(), offered: props.reviewed.version, running: props.plugin.version })} />
        </p>
        <Show
          when={!props.reviewed.isMismatched}
          fallback={
            <InlineAlert severity="danger">
              <Prose text={sentence("plugins-update-unknown-permissions", { plugin: name(), version: props.reviewed.version })} />
            </InlineAlert>
          }
        >
          <CapabilityList label={message("plugins-new-permissions")} capabilities={props.reviewed.capabilities} />
          <HighRiskConsent pluginName={name()} capabilities={props.reviewed.capabilities} isUnderstood={isUnderstood()} onChange={setUnderstood} />
        </Show>
      </div>
    </Sheet>
  );
}

/** **Update**: `plugin.update` names the version reviewed, so the engine refuses it once another is on offer. */
export function UpdateButton(props: { plugins: Plugins; entry: PluginEntry; toast: (message: Words) => void }) {
  const [isBusy, setBusy] = createSignal(false);
  const [reviewing, setReviewing] = createSignal<Reviewed>();
  const update = (version: string) => {
    setReviewing(undefined);
    setBusy(true);
    props.plugins.gateway
      .update(props.entry.plugin.id, version)
      .catch((error: unknown) => props.toast(sentence("plugins-update-failed", { plugin: props.entry.plugin.name, reason: withoutStop(pluginReason(error)) })))
      .finally(() => setBusy(false));
  };
  const start = (offer: Offer) => (needsReview(offer) ? setReviewing(reviewedOf(offer)) : update(offer.version));
  return (
    <Show when={props.plugins.gateway.has("update") ? props.entry.plugin.update : undefined}>
      {(offered) => (
        <>
          <Button isBusy={isBusy()} onClick={() => start(offered())}>
            {needsReview(offered()) ? message("plugins-update-to-version-dots", { version: offered().version }) : message("plugins-update-to-version", { version: offered().version })}
          </Button>
          <Show when={reviewing()} keyed>
            {(reviewed) => <UpdateApproval plugin={props.entry.plugin} reviewed={reviewed} onApprove={() => update(reviewed.version)} onKeep={() => setReviewing(undefined)} />}
          </Show>
        </>
      )}
    </Show>
  );
}
