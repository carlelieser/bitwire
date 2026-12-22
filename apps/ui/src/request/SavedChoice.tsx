// A saved secret of the Advanced section, which is never read back: kept,
// replaced by what is typed, or removed.

import { type JSX, Show } from "solid-js";

export interface SavedChoiceProps {
  label: string;
  /** What a saved one reads as; nothing while none is saved. */
  summary: string | undefined;
  /** In place of the summary's sentence, for a secret shown as fields that read "Saved". */
  preview?: JSX.Element;
  kind: "keep" | "set" | "clear";
  onKeep: () => void;
  onReplace: () => void;
  onRemove: () => void;
  children: JSX.Element;
}

/** Where focus goes after a choice, so the keyboard is not left on a button that has gone. */
const FOCUS_AFTER = { replace: "input:not([type='radio'])", remove: "[data-action='keep']", keep: "[data-action='replace']" } as const;

function ChoiceButton(props: { action: "keep" | "replace" | "remove"; label: string; onClick: () => void }) {
  return (
    <button type="button" class="bw-button" data-action={props.action} onClick={() => props.onClick()}>
      {props.label}
    </button>
  );
}

/** A saved secret: kept, replaced by what is typed, or removed; with nothing saved, only the fields. */
export function SavedChoice(props: SavedChoiceProps) {
  let root: HTMLDivElement | undefined;
  const choose = (action: keyof typeof FOCUS_AFTER, apply: () => void) => {
    apply();
    queueMicrotask(() => root?.querySelector<HTMLElement>(FOCUS_AFTER[action])?.focus());
  };
  return (
    <Show when={props.summary} fallback={props.children}>
      {(summary) => (
        <div class="request-saved" role="group" aria-label={props.label} ref={root}>
          <Show when={props.kind !== "set"}>
            <span class="request-saved-label">{props.label}</span>
          </Show>
          <Show when={props.kind === "keep"}>
            {props.preview ?? <p class="request-saved-text">{summary()}</p>}
            <div class="request-saved-actions">
              <ChoiceButton action="replace" label="Replace…" onClick={() => choose("replace", props.onReplace)} />
              <ChoiceButton action="remove" label="Remove" onClick={() => choose("remove", props.onRemove)} />
            </div>
          </Show>
          <Show when={props.kind === "clear"}>
            <p class="request-saved-text">{`${props.label} will be removed when you save.`}</p>
            <div class="request-saved-actions">
              <ChoiceButton action="keep" label="Keep" onClick={() => choose("keep", props.onKeep)} />
            </div>
          </Show>
          <Show when={props.kind === "set"}>
            {props.children}
            <div class="request-saved-actions">
              <ChoiceButton action="keep" label="Keep saved" onClick={() => choose("keep", props.onKeep)} />
            </div>
          </Show>
        </div>
      )}
    </Show>
  );
}
