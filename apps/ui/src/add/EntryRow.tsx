import { RotateCw } from "lucide-solid";
import { Match, Show, Switch } from "solid-js";

import { Prose, SegmentedControl } from "../components";
import { message, plain, sentence } from "../i18n";
import { formatSize, type SizeBase, viewLabel, viewState } from "../jobs/format";
import { FileIcon } from "../jobs/icons";
import type { AddForm } from "./form";
import { entryOptions } from "../request/model";
import { linkWithoutLogin } from "../request/signIn";
import { type NameState, previewOf } from "./namePreview";
import { clashLine, isReplaceRuledOut } from "./nameClash";
import { pathTooLong, pathTooLongReason } from "./pathRefusal";
import type { PluginBlocker } from "./pluginForms";
import { PluginNotes } from "./PluginSections";
import { busyWords } from "./busyWords";
import { blocksAdding, displayName, hasBadChecksum, hasOptionProblem, isOverwritten, type Entry, typeLabel } from "./model";
import { notAvailable, torrentsUnavailable } from "./torrentGate";

function choices() {
  return [
    { value: "skip", label: message("add-row-choice-skip") },
    { value: "add", label: message("add-row-choice-add-again") },
    { value: "replace", label: message("add-row-choice-replace") },
  ] as const;
}

/** A row's controls but its checkbox are reached with Left and Right, so the list stays one stop for Tab. */
const BESIDE_CHECKBOX = -1;

export interface RowPlace {
  /** 1 for the first row. */
  position: number;
  size: number;
  isSelected: boolean;
  /** The row whose checkbox Tab reaches in the list; other rows are reached with the arrow keys, and a row's other controls with Left and Right. */
  isTabStop: boolean;
  /** Called with the row's element once it is drawn. */
  attach: (row: HTMLElement) => void;
}

export function EntryRow(props: { entry: Entry; form: AddForm; sizeBase: SizeBase; names: (() => NameState) | undefined; place: RowPlace }) {
  const name = () => displayName(props.entry);
  const probe = () => (props.entry.status.kind === "ready" ? props.entry.status.probe : undefined);
  const preview = () => (props.names === undefined ? undefined : previewOf(props.names(), props.entry.input));
  const clash = () => clashLine(preview());
  const extension = () => name().match(/(\.[^.]+)$/)?.[1] ?? "";
  const tabIndex = () => (props.place.isTabStop ? 0 : -1);
  let checkbox: HTMLInputElement | undefined;
  /** Retry's button gives way to "Checking…", so focus stays in the row, on its checkbox. */
  const retry = () => {
    checkbox?.focus();
    props.form.retry(props.entry.input);
  };
  return (
    <div ref={(element) => props.place.attach(element)} class="add-entry" role="listitem" aria-posinset={props.place.position} aria-setsize={props.place.size} aria-current={props.form.count() > 1 && props.place.isSelected} onClick={() => props.form.select(props.entry.input)} onFocusIn={() => props.form.select(props.entry.input)}>
      <input ref={checkbox} type="checkbox" tabIndex={tabIndex()} checked={props.entry.isChecked} disabled={props.entry.status.kind === "unavailable"} aria-label={message("add-row-add", { name: name() })} onChange={() => props.form.toggle(props.entry.input)} />
      <FileIcon extension={extension()} />
      <span class="add-entry-name" title={linkWithoutLogin(props.entry.input)}>
        {name()}
      </span>
      <Show when={!isUnanswered(props.entry) && !props.form.paths.isRefused(props.entry)}>
        <span class="add-entry-size numeric">{probe()?.size === undefined ? "" : formatSize(probe()?.size, props.sizeBase)}</span>
        <span class="add-entry-type">{probe() === undefined ? "" : typeLabel(probe()?.mime)}</span>
      </Show>
      <EntryStatus entry={props.entry} plugin={props.form.plugins.blocker(props.entry)} isPathRefused={props.form.paths.isRefused(props.entry)} onRetry={retry} />
      <Show when={props.form.count() > 1 && blocksAdding(props.entry) && hasBadChecksum(props.entry)}>
        <div class="add-entry-checksum">{message("add-row-checksum-not-recognized")}</div>
      </Show>
      <Show when={clash()}>
        {(line) => (
          <div class="add-entry-clash" classList={{ "is-warning": line().severity === "warning" }}>
            {plain(line().text)}
          </div>
        )}
      </Show>
      <Show when={props.entry.duplicate}>
        {(duplicate) => (
          <div class="add-entry-duplicate">
            <span>{message("add-row-already-in-downloads", { state: viewLabel(viewState(duplicate().of.state)).toLowerCase() })}</span>
            <SegmentedControl label={message("add-row-what-to-do", { name: name() })} value={duplicate().choice} options={choices()} tabIndex={BESIDE_CHECKBOX} onChange={(choice) => props.form.choose(props.entry.input, choice)} />
          </div>
        )}
      </Show>
      <Show when={props.form.count() > 1 && isOverwritten(props.entry) && !isReplaceRuledOut(preview())}>
        <div class="add-entry-note">{message("add-row-overwrite-on", { name: name() })}</div>
      </Show>
      <PluginNotes notes={props.form.plugins.notes(props.entry)} />
      <Show when={props.entry.duplicate?.choice === "skip" && entryOptions(props.entry.request) !== undefined}>
        <div class="add-entry-note">{message("add-row-options-not-applied-skipped")}</div>
      </Show>
    </div>
  );
}

function isUnanswered(entry: Entry): boolean {
  return entry.status.kind === "failed" || entry.status.kind === "busy" || entry.status.kind === "unavailable";
}

function RetryButton(props: { onRetry: () => void }) {
  return (
    <button type="button" class="bw-icon-button" aria-label={message("add-row-retry")} tabIndex={BESIDE_CHECKBOX} onClick={() => props.onRetry()}>
      <RotateCw size={14} stroke-width={1.75} aria-hidden={true} />
    </button>
  );
}

function EntryStatus(props: { entry: Entry; plugin: PluginBlocker | undefined; isPathRefused: boolean; onRetry: () => void }) {
  return (
    <span class="add-entry-status" classList={{ "is-unanswered": isUnanswered(props.entry) || props.isPathRefused, "is-wrapping": props.isPathRefused }} role="status">
      <Switch>
        <Match when={props.entry.sizeRefusal}>
          {(reason) => (
            <span class="failed">
              {message("add-row-too-large")}
              <span class="failed-reason">{reason()}</span>
            </span>
          )}
        </Match>
        <Match when={props.entry.categoryRefusal !== undefined}>
          <span class="failed">
            {message("add-row-category-refused")}
            <span class="failed-reason">{message("add-row-see-category")}</span>
          </span>
        </Match>
        <Match when={props.isPathRefused}>
          <span class="failed">
            {pathTooLong()}
            <span class="failed-reason">{pathTooLongReason()}</span>
          </span>
        </Match>
        <Match when={props.entry.status.kind === "unavailable"}>
          <span class="failed">
            {notAvailable()}
            <span class="failed-reason">{torrentsUnavailable()}</span>
          </span>
        </Match>
        <Match when={props.entry.status.kind === "checking"}>
          <span class="add-spinner" aria-hidden={true} />
          {message("add-row-checking")}
        </Match>
        <Match when={props.entry.status.kind === "refused"}>
          <span class="failed">
            {message("add-row-options-refused")}
            <span class="failed-reason">{message("add-row-see-advanced")}</span>
          </span>
        </Match>
        <Match when={hasOptionProblem(props.entry)}>
          <span class="failed">
            {message("add-row-options-not-valid")}
            <span class="failed-reason">{message("add-row-see-advanced")}</span>
          </span>
        </Match>
        <Match when={props.plugin}>
          {(blocker) => (
            <span class="failed">
              {blocker().text}
              <span class="failed-reason">
                <Prose text={sentence("plugins-see", { plugin: blocker().plugin })} />
              </span>
            </span>
          )}
        </Match>
        <Match when={props.entry.status.kind === "ready" && props.entry.status.probe.size === undefined}>
          <span class="secondary">{message("add-row-size-unknown")}</span>
        </Match>
        <Match when={props.entry.status.kind === "failed" ? props.entry.status : undefined}>
          {(failed) => (
            <>
              <span class="failed">
                {failed().needsSignIn === true ? message("add-row-sign-in-required") : message("add-row-failed")}
                <span class="failed-reason">{failed().reason}</span>
              </span>
              <Show when={failed().needsSignIn === true} fallback={<RetryButton onRetry={props.onRetry} />}>
                <button type="button" class="bw-button" tabIndex={BESIDE_CHECKBOX} onClick={() => props.onRetry()}>
                  {message("add-row-sign-in")}
                </button>
              </Show>
            </>
          )}
        </Match>
        <Match when={props.entry.status.kind === "busy" ? props.entry.status : undefined}>
          {(busy) => {
            const words = () => busyWords(busy().why, Date.now() / 1000);
            return (
              <>
                <span class="info">
                  {words().title}
                  <span class="failed-reason">{words().reason}</span>
                </span>
                <RetryButton onRetry={props.onRetry} />
              </>
            );
          }}
        </Match>
      </Switch>
    </span>
  );
}
