import { createMemo, For, type JSX, Show } from "solid-js";

import { InlineAlert, PluginText, Prose } from "../components";
import type { JobView } from "../engine/rpc.gen";
import { message, plain, sentence, type Words } from "../i18n";
import type { SizeBase } from "../jobs/format";
import { useAvailablePlugins } from "./context";
import { formatMeta } from "./metaFormat";
import { contributors, panelsFor, type PanelRowValue, type PluginPause, pluginPause } from "./surfaces";

/** Each fix's words, its button, and how loud its alert is: a sign-in failure is a failure. */
const PAUSES: Readonly<Record<PluginPause["kind"], { text: (plugin: string) => Words; label: (plugin: string) => Words; severity: "warning" | "danger" }>> = {
  answer: { text: (plugin) => sentence("plugins-pause-answer", { plugin }), label: () => message("plugins-answer"), severity: "warning" },
  turnOn: { text: (plugin) => sentence("plugins-pause-turn-on", { plugin }), label: (plugin) => sentence("plugins-pause-turn-on-action", { plugin }), severity: "warning" },
  signIn: { text: (plugin) => sentence("plugins-pause-sign-in", { plugin }), label: (plugin) => sentence("plugins-pause-sign-in-action", { plugin }), severity: "danger" },
};

export interface PluginPauseAlertProps {
  job: JobView;
  isDisabled: boolean;
  fallback: JSX.Element;
}

/** The alert a plugin's pause or sign-in failure takes the place of the app's own with; `fallback` while there is none. */
export function PluginPauseAlert(props: PluginPauseAlertProps) {
  const plugins = useAvailablePlugins();
  const pause = createMemo(() => (plugins === undefined ? undefined : pluginPause(props.job, plugins.gateway.jobFields(props.job), contributors(plugins.entries()))));
  const act = (shown: PluginPause) => {
    const jobId = props.job.id;
    const plugin = { id: shown.pluginId, name: shown.pluginName };
    if (shown.kind === "answer") {
      plugins?.runner.answer(jobId, plugin, shown.form);
    } else if (shown.kind === "turnOn") {
      void plugins?.runner.turnOn(plugin);
    } else {
      void plugins?.runner.run({ pluginId: plugin.id, pluginName: plugin.name, actionId: shown.actionId, label: plain(PAUSES.signIn.label(plugin.name)), jobIds: [jobId], isFromFailedJob: true });
    }
  };
  return (
    <Show when={pause()} fallback={props.fallback}>
      {(shown) => (
        <InlineAlert severity={PAUSES[shown().kind].severity} action={{ label: PAUSES[shown().kind].label(shown().pluginName), onClick: () => act(shown()), isDisabled: props.isDisabled }}>
          <Prose text={PAUSES[shown().kind].text(shown().pluginName)} />
        </InlineAlert>
      )}
    </Show>
  );
}

function RowValue(props: { row: PanelRowValue; pluginName: string; sizeBase: SizeBase }) {
  const plugins = useAvailablePlugins();
  const text = () => formatMeta(props.row.value, props.row.format, props.sizeBase);
  return (
    <Show when={props.row.link} fallback={<PluginText text={text()} />}>
      {(link) => (
        <>
          <PluginText text={text()} />{" "}
          <button type="button" class="bw-link-button" onClick={() => plugins?.runner.openLink(link(), props.pluginName)}>
            {message("plugins-open")}
          </button>
        </>
      )}
    </Show>
  );
}

export function PluginPanels(props: { job: JobView; sizeBase: SizeBase }) {
  const plugins = useAvailablePlugins();
  const panels = createMemo(() => (plugins === undefined ? [] : panelsFor(contributors(plugins.entries()), props.job, plugins.gateway.jobFields(props.job))));
  return (
    <For each={panels()}>
      {(panel) => (
        <section class="plugin-panel" aria-label={message("plugins-panel-from", { label: panel.panel.label, plugin: panel.pluginName })}>
          <h3 class="plugin-panel-title">
            <PluginText text={panel.panel.label} />
          </h3>
          <dl class="detail-list">
            <For each={panel.rows}>
              {(row) => (
                <>
                  <dt>
                    <PluginText text={row.label} />
                  </dt>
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
