// A plugin page's **Update** (FEATURES §5 "Install review"): an update
// that asks for new capabilities opens a sheet listing only those, and
// installs on **Approve and update**.

import { createSignal, Show } from "solid-js";

import { Button, Sheet } from "../../components";
import { endSentence } from "../../engine/errors";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { pluginReason } from "../pluginText";
import type { CapabilityView, PluginView } from "../wire";
import { CapabilityList, HighRiskConsent, isConsented } from "./CapabilityReview";

/** An update that asks for new capabilities shows only those, and installs on **Approve and update** (FEATURES §5 "Install review"). */
function UpdateApproval(props: { plugin: PluginView; version: string; capabilities: readonly CapabilityView[]; onApprove: () => void; onKeep: () => void }) {
  const [isUnderstood, setUnderstood] = createSignal(false);
  const footer = (
    <>
      <Button onClick={() => props.onKeep()}>Keep current version</Button>
      <Button variant="primary" disabled={!isConsented(props.capabilities, isUnderstood())} onClick={() => props.onApprove()}>
        Approve and update
      </Button>
    </>
  );
  return (
    <Sheet title={`Update ${props.plugin.name} to ${props.version}?`} fromPlugin={props.plugin.name} isOpen={true} width={520} onClose={() => props.onKeep()} footer={footer}>
      <div class="plugin-sheet-body">
        <p class="plugin-message">{`${props.plugin.name} ${props.version} asks for new permissions. Until you approve them, ${props.plugin.name} ${props.plugin.version} keeps running.`}</p>
        <CapabilityList label="New permissions" capabilities={props.capabilities} />
        <HighRiskConsent pluginName={props.plugin.name} capabilities={props.capabilities} isUnderstood={isUnderstood()} onChange={setUnderstood} />
      </div>
    </Sheet>
  );
}

export function UpdateButton(props: { plugins: Plugins; entry: PluginEntry; toast: (message: string) => void }) {
  const [isBusy, setBusy] = createSignal(false);
  const [isAsking, setAsking] = createSignal(false);
  const update = () => {
    setAsking(false);
    setBusy(true);
    props.plugins.gateway
      .update(props.entry.plugin.id)
      .catch((error: unknown) => props.toast(`Couldn't update ${props.entry.plugin.name}: ${endSentence(pluginReason(error))}`))
      .finally(() => setBusy(false));
  };
  return (
    <Show when={props.entry.plugin.update}>
      {(offered) => (
        <>
          <Button isBusy={isBusy()} onClick={() => (offered().addsCapabilities ? setAsking(true) : update())}>
            {offered().addsCapabilities ? `Update to ${offered().version}…` : `Update to ${offered().version}`}
          </Button>
          <Show when={isAsking()}>
            <UpdateApproval plugin={props.entry.plugin} version={offered().version} capabilities={offered().newCapabilities ?? []} onApprove={update} onKeep={() => setAsking(false)} />
          </Show>
        </>
      )}
    </Show>
  );
}
