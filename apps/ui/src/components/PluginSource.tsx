import { Puzzle } from "lucide-solid";
import { type JSX, Show } from "solid-js";

/**
 * The app's own line naming the plugin a sheet or dialog comes from, drawn
 * first in its title so a screen reader reads it first (PLUGINS §7.5
 * "Attribution"); no plugin text takes its style.
 */
export function PluginSource(props: { plugin: string }) {
  return (
    <span class="bw-sheet-source">
      <Puzzle size={12} aria-hidden="true" />
      <span>From {props.plugin}</span>
    </span>
  );
}

/** The title of a sheet or dialog, after the app's line when a plugin's content is in it. */
export function AttributedTitle(props: { fromPlugin: string | undefined; children: JSX.Element }) {
  return (
    <>
      <Show when={props.fromPlugin}>
        {(plugin) => (
          <>
            <PluginSource plugin={plugin()} />{" "}
          </>
        )}
      </Show>
      <span class="bw-sheet-title-text">{props.children}</span>
    </>
  );
}
