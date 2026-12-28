import { type JSX, Show } from "solid-js";
import { message } from "../i18n";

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
function focusAfter(action: "keep" | "replace" | "remove"): string {
  return action === "replace" ? "input:not([type='radio'])" : action === "remove" ? "[data-action='keep']" : "[data-action='replace']";
}

function ChoiceButton(props: { action: "keep" | "replace" | "remove"; label: string; onClick: () => void }) {
  return (
    <button type="button" class="bw-button" data-action={props.action} onClick={() => props.onClick()}>
      {props.label}
    </button>
  );
}

export function SavedChoice(props: SavedChoiceProps) {
  let root: HTMLDivElement | undefined;
  const choose = (action: "keep" | "replace" | "remove", apply: () => void) => {
    apply();
    queueMicrotask(() => root?.querySelector<HTMLElement>(focusAfter(action))?.focus());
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
              <ChoiceButton action="replace" label={message("request-saved-choice-replace")} onClick={() => choose("replace", props.onReplace)} />
              <ChoiceButton action="remove" label={message("request-saved-choice-remove")} onClick={() => choose("remove", props.onRemove)} />
            </div>
          </Show>
          <Show when={props.kind === "clear"}>
            <p class="request-saved-text">{message("request-will-be-removed", { label: props.label })}</p>
            <div class="request-saved-actions">
              <ChoiceButton action="keep" label={message("request-saved-choice-keep")} onClick={() => choose("keep", props.onKeep)} />
            </div>
          </Show>
          <Show when={props.kind === "set"}>
            {props.children}
            <div class="request-saved-actions">
              <ChoiceButton action="keep" label={message("request-saved-choice-keep-saved")} onClick={() => choose("keep", props.onKeep)} />
            </div>
          </Show>
        </div>
      )}
    </Show>
  );
}
