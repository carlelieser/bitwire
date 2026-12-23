import { RotateCw } from "lucide-solid";
import { createSelector, For, Match, Show, Switch } from "solid-js";

import { SegmentedControl } from "../components";
import { formatSize, type SizeBase, VIEW_LABELS, viewState } from "../jobs/format";
import { FileIcon } from "../jobs/icons";
import type { AddForm } from "./form";
import { entryOptions } from "../request/model";
import { linkWithoutLogin } from "../request/signIn";
import { type NameState, previewOf } from "./namePreview";
import { clashLine, isReplaceRuledOut } from "./nameClash";
import type { PluginBlocker } from "./pluginForms";
import { PluginNotes } from "./PluginSections";
import { blocksAdding, displayName, hasBadChecksum, hasOptionProblem, isOverwritten, type Entry, typeLabel } from "./model";

const CHOICES = [
  { value: "skip", label: "Skip" },
  { value: "add", label: "Add again" },
  { value: "replace", label: "Replace" },
] as const;

/** One row per entry: checkbox, name, size, type, status (FEATURES §5 "Add dialog"). */
export function EntryList(props: { form: AddForm; sizeBase: SizeBase; names?: (() => NameState) | undefined }) {
  const isSelected = createSelector(() => props.form.selected()?.input);
  return (
    <>
      <div class="add-entries" role="list" aria-label="Downloads to add">
        <For each={props.form.order()}>
          {(input) => <Show when={props.form.row(input)}>{(entry) => <EntryRow entry={entry()} form={props.form} sizeBase={props.sizeBase} names={props.names} isSelected={isSelected(input)} />}</Show>}
        </For>
      </div>
      <ClashAnnouncement form={props.form} names={props.names} />
    </>
  );
}

/** Read aloud, never drawn: the name line of the row being edited, once the engine has answered for it; the other rows' lines stay quiet. */
function ClashAnnouncement(props: { form: AddForm; names: (() => NameState) | undefined }) {
  const text = () => {
    const entry = props.form.selected();
    if (entry === undefined || props.names === undefined) {
      return "";
    }
    const line = clashLine(previewOf(props.names(), entry.input));
    return line === undefined ? "" : `${displayName(entry)}: ${line.text}`;
  };
  return (
    <div class="add-clash-announcement" role="status" aria-live="polite">
      {text()}
    </div>
  );
}

function EntryRow(props: { entry: Entry; form: AddForm; sizeBase: SizeBase; names: (() => NameState) | undefined; isSelected: boolean }) {
  const name = () => displayName(props.entry);
  const probe = () => (props.entry.status.kind === "ready" ? props.entry.status.probe : undefined);
  const preview = () => (props.names === undefined ? undefined : previewOf(props.names(), props.entry.input));
  const clash = () => clashLine(preview());
  const extension = () => name().match(/(\.[^.]+)$/)?.[1] ?? "";
  return (
    <div class="add-entry" role="listitem" aria-current={props.form.count() > 1 && props.isSelected} onClick={() => props.form.select(props.entry.input)} onFocusIn={() => props.form.select(props.entry.input)}>
      <input type="checkbox" checked={props.entry.isChecked} aria-label={`Add ${name()}`} onChange={() => props.form.toggle(props.entry.input)} />
      <FileIcon extension={extension()} />
      <span class="add-entry-name" title={linkWithoutLogin(props.entry.input)}>
        {name()}
      </span>
      <Show when={props.entry.status.kind !== "failed"}>
        <span class="add-entry-size numeric">{probe()?.size === undefined ? "" : formatSize(probe()?.size, props.sizeBase)}</span>
        <span class="add-entry-type">{probe() === undefined ? "" : typeLabel(probe()?.mime)}</span>
      </Show>
      <EntryStatus entry={props.entry} plugin={props.form.plugins.blocker(props.entry)} onRetry={() => props.form.retry(props.entry.input)} />
      <Show when={props.form.count() > 1 && blocksAdding(props.entry) && hasBadChecksum(props.entry)}>
        <div class="add-entry-checksum">Checksum not recognized</div>
      </Show>
      <Show when={clash()}>
        {(line) => (
          <div class="add-entry-clash" classList={{ "is-warning": line().severity === "warning" }}>
            {line().text}
          </div>
        )}
      </Show>
      <Show when={props.entry.duplicate}>
        {(duplicate) => (
          <div class="add-entry-duplicate">
            <span>Already in downloads ({VIEW_LABELS[viewState(duplicate().of.state)].toLowerCase()})</span>
            <SegmentedControl label={`What to do with ${name()}`} value={duplicate().choice} options={CHOICES} onChange={(choice) => props.form.choose(props.entry.input, choice)} />
          </div>
        )}
      </Show>
      <Show when={props.form.count() > 1 && isOverwritten(props.entry) && !isReplaceRuledOut(preview())}>
        <div class="add-entry-note">{`Overwrite is on: an existing ${name()} is replaced.`}</div>
      </Show>
      <PluginNotes notes={props.form.plugins.notes(props.entry)} />
      <Show when={props.entry.duplicate?.choice === "skip" && entryOptions(props.entry.request) !== undefined}>
        <div class="add-entry-note">Its options won't be applied while it is skipped.</div>
      </Show>
    </div>
  );
}

function EntryStatus(props: { entry: Entry; plugin: PluginBlocker | undefined; onRetry: () => void }) {
  return (
    <span class="add-entry-status" classList={{ "is-failed": props.entry.status.kind === "failed" }} role="status">
      <Switch>
        <Match when={props.entry.categoryRefusal !== undefined}>
          <span class="failed">
            Category refused
            <span class="failed-reason">See Category</span>
          </span>
        </Match>
        <Match when={props.entry.status.kind === "checking"}>
          <span class="add-spinner" aria-hidden={true} />
          Checking…
        </Match>
        <Match when={props.entry.status.kind === "refused"}>
          <span class="failed">
            Options refused
            <span class="failed-reason">See Advanced</span>
          </span>
        </Match>
        <Match when={hasOptionProblem(props.entry)}>
          <span class="failed">
            Options not valid
            <span class="failed-reason">See Advanced</span>
          </span>
        </Match>
        <Match when={props.plugin}>
          {(blocker) => (
            <span class="failed">
              {blocker().text}
              <span class="failed-reason">{`See ${blocker().plugin}`}</span>
            </span>
          )}
        </Match>
        <Match when={props.entry.status.kind === "ready" && props.entry.status.probe.size === undefined}>
          <span class="secondary">Size unknown</span>
        </Match>
        <Match when={props.entry.status.kind === "failed" ? props.entry.status : undefined}>
          {(failed) => (
            <>
              <span class="failed">
                {failed().needsSignIn === true ? "Sign-in required" : "Failed"}
                <span class="failed-reason">{failed().reason}</span>
              </span>
              <Show
                when={failed().needsSignIn === true}
                fallback={
                  <button type="button" class="bw-icon-button" aria-label="Retry" onClick={() => props.onRetry()}>
                    <RotateCw size={14} stroke-width={1.75} aria-hidden={true} />
                  </button>
                }
              >
                <button type="button" class="bw-button" onClick={() => props.onRetry()}>
                  Sign in
                </button>
              </Show>
            </>
          )}
        </Match>
      </Switch>
    </span>
  );
}
