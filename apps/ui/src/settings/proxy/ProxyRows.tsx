// The Proxies section (FEATURES F-5.1): the rows that apply to the mode shown,
// and no others (P-47 point 2).

import { type JSX, Show } from "solid-js";

import { EngineSwitchSetting } from "../EngineFields";
import type { EngineSettingsStore } from "../engine";
import type { Section } from "../catalog";
import { BypassSetting } from "./BypassSetting";
import { HostSetting, PortSetting, TypeSetting } from "./ManualFields";
import { ModeSetting } from "./ModeSetting";
import { createProxyState } from "./state";

export function ProxyRows(props: { engine: EngineSettingsStore; section: Section }) {
  const state = createProxyState(props.engine);
  const row = (id: string, isShown: () => boolean, content: (label: string) => JSX.Element) => (
    <Show when={isShown() ? props.section.settings[id] : undefined}>{(label) => content(label())}</Show>
  );
  const isManual = () => state.shownMode() === "manual";
  const isSocks = () => state.keys()?.kind === "socks5";
  const field = { engine: props.engine, state };
  return (
    <>
      {row("mode", () => true, (label) => (
        <ModeSetting {...field} label={label} />
      ))}
      {row("type", isManual, (label) => (
        <TypeSetting state={state} label={label} />
      ))}
      {row("host", isManual, (label) => (
        <HostSetting {...field} label={label} />
      ))}
      {row("port", isManual, (label) => (
        <PortSetting {...field} label={label} />
      ))}
      {row("remoteDns", () => isManual() && isSocks(), (label) => (
        <EngineSwitchSetting engine={state.heldEngine} setting="proxy.remote_dns" label={label} refusal={state.problemOf("remoteDns")} onEdit={() => state.edited("remoteDns")} />
      ))}
      {row("bypass", () => state.shownMode() !== "none", (label) => (
        <BypassSetting {...field} label={label} />
      ))}
    </>
  );
}
