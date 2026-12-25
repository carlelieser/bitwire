// The capabilities a package asks for, as the install review and the update
// approval list them (FEATURES §5 "Install review"): one row each with its
// icon, sentence, risk chip, and an "Optional" chip, and for high-risk ones a
// warning and "I understand this plugin can …", which the confirm needs.

import { Bell, Cable, Database, FilePen, FileSearch, FolderOpen, Globe, KeyRound, ListChecks, SquareTerminal } from "lucide-solid";
import { type Component, For, Show } from "solid-js";
import { Dynamic } from "solid-js/web";

import { Checkbox, InlineAlert, Prose } from "../../components";
import { sentence } from "../../i18n";
import type { CapabilityView } from "../wire";
import { capabilityWords } from "./capabilityWords";
import { capabilitySentence, lowerFirst, understanding } from "./sentences";

const ICONS: Readonly<Record<CapabilityView["name"], Component<{ size: number; "aria-hidden": boolean }>>> = {
  network: Globe,
  sockets: Cable,
  credentials: KeyRound,
  storage: Database,
  "files.read": FileSearch,
  "files.write": FilePen,
  "files.fs": FolderOpen,
  exec: SquareTerminal,
  "engine.jobs": ListChecks,
  notify: Bell,
};

const RISKS: Readonly<Record<CapabilityView["risk"], string>> = { low: "Low risk", medium: "Medium risk", high: "High risk" };

function CapabilityLine(props: { capability: CapabilityView }) {
  return (
    <li class="plugin-review-row">
      <Dynamic component={ICONS[props.capability.name]} size={16} aria-hidden={true} />
      <span class="plugin-review-sentence">
        <Prose text={capabilityWords(props.capability)} />
      </span>
      <Show when={props.capability.state === "unavailable"}>
        <span class="plugin-chip">Not available on this device</span>
      </Show>
      <Show when={props.capability.isOptional}>
        <span class="plugin-chip">Optional</span>
      </Show>
      <span class="plugin-chip" data-risk={props.capability.risk}>
        {RISKS[props.capability.risk]}
      </span>
    </li>
  );
}

export function CapabilityList(props: { label: string; capabilities: readonly CapabilityView[] }) {
  return (
    <ul class="plugin-review-list" aria-label={props.label}>
      <For each={props.capabilities} fallback={<li class="settings-empty">No permissions.</li>}>
        {(capability) => <CapabilityLine capability={capability} />}
      </For>
    </ul>
  );
}

/** The high-risk warning and its checkbox; nothing when no capability is high-risk. */
export function HighRiskConsent(props: { pluginName: string; capabilities: readonly CapabilityView[]; isUnderstood: boolean; onChange: (isUnderstood: boolean) => void }) {
  const risky = () => props.capabilities.filter((capability) => capability.risk === "high").map((capability) => lowerFirst(capabilitySentence(capability)));
  const line = () => understanding(props.capabilities);
  return (
    <Show when={line()}>
      {(label) => (
        <>
          <InlineAlert severity="warning">
            <Prose text={sentence("plugins-consent-high-risk", { plugin: props.pluginName, capability: new Intl.ListFormat("en", { type: "conjunction" }).format(risky()) })} />
          </InlineAlert>
          <Checkbox label={label()} isChecked={props.isUnderstood} onChange={props.onChange} />
        </>
      )}
    </Show>
  );
}

/** Whether the confirm may be pressed: no high-risk capability, or one the person said they understand. */
export const isConsented = (capabilities: readonly CapabilityView[], isUnderstood: boolean) => isUnderstood || understanding(capabilities) === undefined;
