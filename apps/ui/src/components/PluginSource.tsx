import { Puzzle } from "lucide-solid";
import { type JSX, Show } from "solid-js";

import { sentence } from "../i18n";
import { Prose } from "./Prose";

/**
 * The app's own line naming the plugin a sheet or dialog comes from, drawn
 * first in its title so a screen reader reads it first (PLUGINS §7.5
 * "Attribution"); no plugin text takes its style.
 */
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

/** The title of a sheet or dialog; with a plugin's content in it, the app's line first, then the title as its own span. */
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
