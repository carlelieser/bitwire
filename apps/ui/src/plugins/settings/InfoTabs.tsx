// A plugin page's Permissions, Activity, and About tabs (FEATURES §5
// "Plugins"). Every word from the plugin or its log is drawn as text.

import { createResource, createSignal, For, Show } from "solid-js";

import { Button, InlineAlert } from "../../components";
import { endSentence, reasonOf } from "../../engine/errors";
import { formatSize } from "../../jobs/format";
import type { Plugins } from "../context";
import { shownText } from "../text";
import { cleanLogs, pluginReason, type ShownLogs, type ShownTask } from "../pluginText";
import type { CapabilityName, PluginView } from "../wire";
import { capabilityRow } from "./rows";

const at = (seconds: number) => new Date(seconds * 1000).toLocaleString();

export function PermissionsTab(props: { plugins: Plugins; plugin: PluginView; toast: (message: string) => void }) {
  const [pending, setPending] = createSignal<ReadonlySet<CapabilityName>>(new Set());
  const change = async (name: CapabilityName, isGrant: boolean) => {
    setPending((names) => new Set([...names, name]));
    try {
      await (isGrant ? props.plugins.gateway.grant(props.plugin.id, name) : props.plugins.gateway.revoke(props.plugin.id, name));
    } catch (error: unknown) {
      props.toast(`Couldn't ${isGrant ? "allow" : "revoke"} this for ${props.plugin.name}: ${endSentence(reasonOf(error))}`);
    } finally {
      setPending((names) => new Set([...names].filter((each) => each !== name)));
    }
  };
  return (
    <ul class="plugin-capabilities" aria-label="Permissions">
      <For each={props.plugin.capabilities} fallback={<li class="settings-empty">{props.plugin.name} asks for no permissions.</li>}>
        {(capability) => {
          const row = () => capabilityRow(capability);
          return (
            <li class="plugin-capability">
              <div class="plugin-capability-text">
                <span class="plugin-capability-title">{row().title}</span>
                <span class="plugin-list-meta">{[row().scope, row().risk].filter((part) => part !== "").join(" · ")}</span>
              </div>
              <Show when={row().state === "granted"}>
                <Button isBusy={pending().has(capability.name)} label={`Revoke ${row().title}`} onClick={() => void change(capability.name, false)}>
                  Revoke
                </Button>
              </Show>
              <Show when={row().state === "revoked"}>
                <Button isBusy={pending().has(capability.name)} label={`Allow ${row().title}`} onClick={() => void change(capability.name, true)}>
                  Allow
                </Button>
              </Show>
            </li>
          );
        }}
      </For>
    </ul>
  );
}

function Counters(props: { calls: number; faults: number; peak: number; dropped: number }) {
  return (
    <dl class="detail-list plugin-counters">
      <dt>Calls</dt>
      <dd>{props.calls.toLocaleString()}</dd>
      <dt>Errors in the last 10 minutes</dt>
      <dd>{props.faults.toLocaleString()}</dd>
      <dt>Peak memory</dt>
      <dd>{formatSize(props.peak, 1000)}</dd>
      <dt>Dropped events</dt>
      <dd>{props.dropped.toLocaleString()}</dd>
    </dl>
  );
}

function Tasks(props: { tasks: readonly ShownTask[]; onRun: (task: ShownTask) => void }) {
  return (
    <ul class="plugin-tasks" aria-label="Scheduled tasks">
      <For each={props.tasks}>
        {(task) => (
          <li class="plugin-capability">
            <div class="plugin-capability-text">
              <span class="plugin-capability-title">{task.label}</span>
              <span class="plugin-list-meta">{`Last run ${task.lastRunAt === undefined ? "never" : at(task.lastRunAt)} · Next ${task.nextRunAt === undefined ? "not scheduled" : at(task.nextRunAt)}`}</span>
            </div>
            <Button label={`Run ${task.label} now`} onClick={() => props.onRun(task)}>
              Run now
            </Button>
          </li>
        )}
      </For>
    </ul>
  );
}

function Log(props: { entries: ShownLogs["entries"] }) {
  return (
    <ol class="plugin-log" aria-label="Log">
      <For each={props.entries} fallback={<li class="settings-empty">Nothing logged yet.</li>}>
        {(entry) => (
          <li class={`plugin-log-entry plugin-log-${entry.level}`}>
            <time>{at(entry.at)}</time> <span class="plugin-log-level">{entry.level}</span> {entry.message}
          </li>
        )}
      </For>
    </ol>
  );
}

export function ActivityTab(props: { plugins: Plugins; plugin: PluginView; toast: (message: string) => void }) {
  const [logs, { refetch }] = createResource(() => props.plugins.gateway.logs(props.plugin.id).then(cleanLogs));
  const runNow = (task: ShownTask) =>
    props.plugins.gateway.run(props.plugin.id, task.name).then(
      () => void refetch(),
      (error: unknown) => props.toast(`Couldn't run ${task.label}: ${endSentence(pluginReason(error))}`),
    );
  return (
    <div class="plugin-activity">
      <Show when={logs.error}>{(error) => <InlineAlert severity="danger" action={{ label: "Retry", onClick: () => void refetch() }}>{`Couldn't read the activity: ${endSentence(reasonOf(error()))}`}</InlineAlert>}</Show>
      <Show when={logs.latest}>
        {(found) => (
          <>
            <Counters calls={found().calls} faults={found().faults} peak={found().peakMemoryBytes} dropped={found().droppedEvents} />
            <Tasks tasks={found().tasks} onRun={(task) => void runNow(task)} />
            <Log entries={found().entries} />
          </>
        )}
      </Show>
    </div>
  );
}

export function AboutTab(props: { plugin: PluginView }) {
  return (
    <div class="plugin-about">
      <p class="plugin-message">{shownText(props.plugin.description, "prose")}</p>
      <Show when={props.plugin.license}>{(license) => <p class="plugin-list-meta">License: {shownText(license(), "value")}</p>}</Show>
      <Show when={props.plugin.readme}>{(readme) => <pre class="plugin-readme">{shownText(readme(), "long")}</pre>}</Show>
    </div>
  );
}
