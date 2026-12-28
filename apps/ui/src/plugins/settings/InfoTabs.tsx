// A plugin page's Permissions, Activity, and About tabs (FEATURES §5
// "Plugins"). Every word from the plugin or its log is drawn as text.

import { createResource, createSignal, For, Show } from "solid-js";

import { Button, ConfirmDialog, InlineAlert, PluginText, Prose } from "../../components";
import { withoutStop } from "../../engine/errors";
import { message, sentence, type Words } from "../../i18n";
import { formatSize } from "../../jobs/format";
import type { Plugins } from "../context";
import { cleanLogs, pluginReason, type ShownLogs, type ShownTask } from "../pluginText";
import type { CapabilityName, CapabilityView, PluginView } from "../wire";
import { allowTitle, allowWarning, understandingWords } from "./capabilityWords";
import { capabilityRow } from "./rows";

const at = (seconds: number) => new Date(seconds * 1000).toLocaleString();

interface CapabilityItemProps {
  plugin: PluginView;
  capability: CapabilityView;
  isBusy: boolean;
  /** Whether the engine serves `plugin.grant` and `plugin.revoke`. */
  canChange: boolean;
  onChange: (isGrant: boolean) => void;
}

/** Allowing a revoked high-risk capability again warns first, and **Allow** needs "I understand…". */
export function RegrantQuestion(props: { plugin: PluginView; capability: CapabilityView; onAllow: () => void; onClose: () => void }) {
  return (
    <ConfirmDialog
      title={allowTitle(props.plugin.name, props.capability)}
      fromPlugin={props.plugin.name}
      body={message("plugins-regrant-body")}
      warning={allowWarning(props.plugin.name, props.capability)}
      checks={[{ id: "understand", label: understandingWords([props.capability]) ?? "", isOn: false }]}
      requires="understand"
      keep={message("add-cancel")}
      confirm={message("plugins-allow-button")}
      confirmVariant="primary"
      onClose={props.onClose}
      onConfirm={props.onAllow}
    />
  );
}

function CapabilityItem(props: CapabilityItemProps) {
  const row = () => capabilityRow(props.capability);
  const [isAsking, setAsking] = createSignal(false);
  const allow = () => (props.capability.risk === "high" ? setAsking(true) : props.onChange(true));
  return (
    <li class="plugin-capability">
      <div class="plugin-capability-text">
        <span class="plugin-capability-title">{row().title}</span>
        <span class="plugin-list-meta">{[row().scope, row().risk].filter((part) => part !== "").join(" · ")}</span>
      </div>
      <Show when={props.canChange && row().state === "granted"}>
        <Button isBusy={props.isBusy} label={message("plugins-revoke", { title: row().title })} onClick={() => props.onChange(false)}>
          {message("plugins-revoke-button")}
        </Button>
      </Show>
      <Show when={props.canChange && row().state === "revoked"}>
        <Button isBusy={props.isBusy} label={message("plugins-allow-named", { title: row().title })} onClick={allow}>
          {message("plugins-allow-button")}
        </Button>
      </Show>
      <Show when={isAsking()}>
        <RegrantQuestion plugin={props.plugin} capability={props.capability} onAllow={() => props.onChange(true)} onClose={() => setAsking(false)} />
      </Show>
    </li>
  );
}

export function PermissionsTab(props: { plugins: Plugins; plugin: PluginView; toast: (message: Words) => void }) {
  const [pending, setPending] = createSignal<ReadonlySet<CapabilityName>>(new Set());
  const change = async (name: CapabilityName, isGrant: boolean) => {
    setPending((names) => new Set([...names, name]));
    try {
      await (isGrant ? props.plugins.gateway.grant(props.plugin.id, name) : props.plugins.gateway.revoke(props.plugin.id, name));
    } catch (error: unknown) {
      props.toast(sentence(isGrant ? "plugins-allow-failed" : "plugins-revoke-failed", { plugin: props.plugin.name, reason: withoutStop(pluginReason(error)) }));
    } finally {
      setPending((names) => new Set([...names].filter((each) => each !== name)));
    }
  };
  return (
    <>
      <ul class="plugin-capabilities" aria-label={message("plugins-permissions-label")}>
        <For each={props.plugin.capabilities} fallback={<li class="settings-empty"><Prose text={sentence("plugins-no-permissions", { plugin: props.plugin.name })} /></li>}>
          {(capability) => <CapabilityItem plugin={props.plugin} capability={capability} canChange={props.plugins.gateway.has("permissions")} isBusy={pending().has(capability.name)} onChange={(isGrant) => void change(capability.name, isGrant)} />}
        </For>
      </ul>
      <Show when={!props.plugins.gateway.has("permissions")}>
        <p class="plugin-list-meta">
          <Prose text={sentence("plugins-permissions-fixed", { plugin: props.plugin.name })} />
        </p>
      </Show>
    </>
  );
}

function Counters(props: { calls: number; faults: number; peak: number; dropped: number }) {
  return (
    <dl class="detail-list plugin-counters">
      <dt>{message("plugins-calls")}</dt>
      <dd>{props.calls.toLocaleString()}</dd>
      <dt>{message("plugins-errors-last-10")}</dt>
      <dd>{props.faults.toLocaleString()}</dd>
      <dt>{message("plugins-peak-memory")}</dt>
      <dd>{formatSize(props.peak, 1000)}</dd>
      <dt>{message("plugins-dropped-events")}</dt>
      <dd>{props.dropped.toLocaleString()}</dd>
    </dl>
  );
}

function Tasks(props: { tasks: readonly ShownTask[]; canRun: boolean; onRun: (task: ShownTask) => void }) {
  return (
    <ul class="plugin-tasks" aria-label={message("plugins-scheduled-tasks-label")}>
      <For each={props.tasks}>
        {(task) => (
          <li class="plugin-capability">
            <div class="plugin-capability-text">
              <span class="plugin-capability-title">
                <PluginText text={task.label} />
              </span>
              <span class="plugin-list-meta">{message("plugins-task-last-run", { last: task.lastRunAt === undefined ? message("plugins-never") : at(task.lastRunAt), next: task.nextRunAt === undefined ? message("plugins-not-scheduled") : at(task.nextRunAt) })}</span>
            </div>
            <Show when={props.canRun}>
              <Button label={message("plugins-run-task-now", { label: task.label })} onClick={() => props.onRun(task)}>
                {message("plugins-run-now")}
              </Button>
            </Show>
          </li>
        )}
      </For>
    </ul>
  );
}

function Log(props: { entries: ShownLogs["entries"] }) {
  return (
    <ol class="plugin-log" aria-label={message("plugins-log-label")}>
      <For each={props.entries} fallback={<li class="settings-empty">{message("plugins-nothing-logged")}</li>}>
        {(entry) => (
          <li class={`plugin-log-entry plugin-log-${entry.level}`}>
            <time>{at(entry.at)}</time> <span class="plugin-log-level">{entry.level}</span> <PluginText text={entry.message} />
          </li>
        )}
      </For>
    </ol>
  );
}

export function ActivityTab(props: { plugins: Plugins; plugin: PluginView; toast: (message: Words) => void }) {
  const [logs, { refetch }] = createResource(() => props.plugins.gateway.logs(props.plugin.id).then(cleanLogs));
  const runNow = (task: ShownTask) =>
    props.plugins.gateway.run(props.plugin.id, task.name).then(
      () => void refetch(),
      (error: unknown) => props.toast(sentence("plugins-task-failed", { task: task.label, reason: withoutStop(pluginReason(error)) })),
    );
  return (
    <div class="plugin-activity">
      <Show when={logs.error}>{(error) => <InlineAlert severity="danger" action={{ label: message("add-retry"), onClick: () => void refetch() }}><Prose text={sentence("plugins-activity-failed", { reason: withoutStop(pluginReason(error())) })} /></InlineAlert>}</Show>
      <Show when={logs.latest}>
        {(found) => (
          <>
            <Counters calls={found().calls} faults={found().faults} peak={found().peakMemoryBytes} dropped={found().droppedEvents} />
            <Tasks tasks={found().tasks} canRun={props.plugins.gateway.has("run")} onRun={(task) => void runNow(task)} />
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
      <p class="plugin-message">
        <PluginText text={props.plugin.description} />
      </p>
      <Show when={props.plugin.license}>
        {(license) => (
          <p class="plugin-list-meta">
            <Prose text={sentence("plugins-license", { license: license() })} />
          </p>
        )}
      </Show>
      <Show when={props.plugin.readme}>
        {(readme) => (
          <pre class="plugin-readme">
            <PluginText text={readme()} />
          </pre>
        )}
      </Show>
    </div>
  );
}
