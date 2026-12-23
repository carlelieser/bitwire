// What the detail pane's Overview shows of plugins (FEATURES §5 "Overview"):
// a pause a plugin caused with **Answer…** or **Turn on {plugin}**, and
// each plugin panel whose `when` holds.

import { createMemo, For, type JSX, Show } from "solid-js";

import { InlineAlert } from "../components";
import type { JobView } from "../engine/rpc.gen";
import type { SizeBase } from "../jobs/format";
import { useAvailablePlugins } from "./context";
import { formatMeta } from "./metaFormat";
import { contributors, panelsFor, type PanelRowValue, pluginPause } from "./surfaces";

const PAUSE_TEXT = {
  answer: (plugin: string) => `${plugin} needs more information.`,
  turnOn: (plugin: string) => `Paused because ${plugin} is turned off.`,
};

/** The pause alert a plugin's pause takes the place of the app's own with; `fallback` while there is none. */
export function PluginPauseAlert(props: { job: JobView; isDisabled: boolean; fallback: JSX.Element }) {
  const plugins = useAvailablePlugins();
  const pause = createMemo(() => (plugins === undefined ? undefined : pluginPause(props.job, plugins.gateway.jobFields(props.job))));
  const act = () => {
    const shown = pause();
    if (shown?.kind === "answer") {
      plugins?.runner.answer(props.job.id, { id: shown.pluginId, name: shown.pluginName }, shown.form);
    } else if (shown !== undefined) {
      void plugins?.runner.turnOn({ id: shown.pluginId, name: shown.pluginName });
    }
  };
  return (
    <Show when={pause()} fallback={props.fallback}>
      {(shown) => (
        <InlineAlert severity="warning" action={{ label: shown().kind === "answer" ? "Answer…" : `Turn on ${shown().pluginName}`, onClick: act, isDisabled: props.isDisabled }}>
          {PAUSE_TEXT[shown().kind](shown().pluginName)}
        </InlineAlert>
      )}
    </Show>
  );
}

function RowValue(props: { row: PanelRowValue; pluginName: string; sizeBase: SizeBase }) {
  const plugins = useAvailablePlugins();
  const text = () => formatMeta(props.row.value, props.row.format, props.sizeBase);
  return (
    <Show when={props.row.link} fallback={text()}>
      {(link) => (
        <>
          {text()}{" "}
          <button type="button" class="bw-link-button" onClick={() => plugins?.runner.openLink(link(), props.pluginName)}>
            Open
          </button>
        </>
      )}
    </Show>
  );
}

/** One section per panel, titled with its label, as label and value rows. */
export function PluginPanels(props: { job: JobView; sizeBase: SizeBase }) {
  const plugins = useAvailablePlugins();
  const panels = createMemo(() => (plugins === undefined ? [] : panelsFor(contributors(plugins.entries()), props.job, plugins.gateway.jobFields(props.job))));
  return (
    <For each={panels()}>
      {(panel) => (
        <section class="plugin-panel" aria-label={`${panel.panel.label}, from ${panel.pluginName}`}>
          <h3 class="plugin-panel-title">{panel.panel.label}</h3>
          <dl class="detail-list">
            <For each={panel.rows}>
              {(row) => (
                <>
                  <dt>{row.label}</dt>
                  <dd>
                    <RowValue row={row} pluginName={panel.pluginName} sizeBase={props.sizeBase} />
                  </dd>
                </>
              )}
            </For>
          </dl>
        </section>
      )}
    </For>
  );
}
