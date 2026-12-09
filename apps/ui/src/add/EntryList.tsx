import { RotateCw } from "lucide-solid";
import { For, Match, Switch } from "solid-js";

import { formatSize, type SizeBase } from "../jobs/format";
import { FileIcon } from "../jobs/icons";
import type { AddForm } from "./form";
import { displayName, type Entry, typeLabel } from "./model";

/** One row per entry: checkbox, name, size, type, status (FEATURES §5 "Add dialog"). */
export function EntryList(props: { form: AddForm; sizeBase: SizeBase }) {
  return (
    <div class="add-entries" role="list" aria-label="Downloads to add">
      <For each={props.form.entries()}>{(entry) => <EntryRow entry={entry} form={props.form} sizeBase={props.sizeBase} />}</For>
    </div>
  );
}

function EntryRow(props: { entry: Entry; form: AddForm; sizeBase: SizeBase }) {
  const name = () => displayName(props.entry);
  const probe = () => (props.entry.status.kind === "ready" ? props.entry.status.probe : undefined);
  const extension = () => name().match(/(\.[^.]+)$/)?.[1] ?? "";
  return (
    <div class="add-entry" role="listitem">
      <input type="checkbox" checked={props.entry.isChecked} aria-label={`Add ${name()}`} onChange={() => props.form.toggle(props.entry.input)} />
      <FileIcon extension={extension()} />
      <span class="add-entry-name" title={props.entry.input}>
        {name()}
      </span>
      <span class="add-entry-size numeric">{probe()?.size === undefined ? "" : formatSize(probe()?.size, props.sizeBase)}</span>
      <span class="add-entry-type">{probe() === undefined ? "" : typeLabel(probe()?.mime)}</span>
      <EntryStatus entry={props.entry} onRetry={() => props.form.probe(props.entry.input)} />
    </div>
  );
}

function EntryStatus(props: { entry: Entry; onRetry: () => void }) {
  return (
    <span class="add-entry-status" role="status">
      <Switch>
        <Match when={props.entry.status.kind === "checking"}>
          <span class="add-spinner" aria-hidden={true} />
          Checking…
        </Match>
        <Match when={props.entry.status.kind === "ready" && props.entry.status.probe.size === undefined}>
          <span class="secondary">Size unknown</span>
        </Match>
        <Match when={props.entry.status.kind === "failed" ? props.entry.status : undefined}>
          {(failed) => (
            <>
              <span class="failed">
                Failed
                <span class="failed-reason">{failed().reason}</span>
              </span>
              <button type="button" class="bw-icon-button" aria-label="Retry" onClick={() => props.onRetry()}>
                <RotateCw size={14} stroke-width={1.75} aria-hidden={true} />
              </button>
            </>
          )}
        </Match>
      </Switch>
    </span>
  );
}
