import { Puzzle } from "lucide-solid";
import { type JSX, Show } from "solid-js";

import { sentence } from "../i18n";
import { Prose } from "./Prose";

/** Drawn first in the title so a screen reader reads it first; no plugin text takes its style (PLUGINS §7.5 "Attribution"). */
export function PluginSource(props: { plugin: string }) {
  return (
    <span class="bw-sheet-source">
      <Puzzle size={12} aria-hidden="true" />
      <span>
        <Prose text={sentence("plugins-from", { plugin: props.plugin })} />
      </span>
    </span>
  );
}

export function AttributedTitle(props: { fromPlugin: string | undefined; children: JSX.Element }) {
  return (
    <Show when={props.fromPlugin} fallback={props.children}>
      {(plugin) => (
        <>
          <PluginSource plugin={plugin()} /> <span class="bw-sheet-title-text">{props.children}</span>
        </>
      )}
    </Show>
  );
}
