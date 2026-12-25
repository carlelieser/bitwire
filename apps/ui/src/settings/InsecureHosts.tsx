// "Skip certificate checks for" (FEATURES §5 "Settings", Advanced): the
// hosts under the warning, each with Remove, and a field that adds one
// only after the person confirms (NFR-S1).

import { For, Show } from "solid-js";

import { Button, ConfirmDialog, InlineAlert } from "../components";
import { isComposingKey } from "../components/composition";
import { message } from "../i18n";
import type { EngineSettingsStore } from "./engine";
import { createHostEditor, fromFile, type HostEditor, INSECURE_HOSTS, RISK } from "./hosts";
import { Row } from "./Row";

const MESSAGE_ID = `${INSECURE_HOSTS}-message`;


export function InsecureHostsSetting(props: { engine: EngineSettingsStore; label: string }) {
  const editor = createHostEditor(props.engine);
  return (
    <Row label={props.label} messageId={MESSAGE_ID} problem={editor.problem()} note={fromFile(props.engine.view()?.sources?.[INSECURE_HOSTS])} fixedBy={props.engine.fixedBy(INSECURE_HOSTS)}>
      <div class="setting-hosts">
        <InlineAlert severity="warning">{RISK}</InlineAlert>
        <HostList editor={editor} label={props.label} />
        <AddHost editor={editor} />
      </div>
      {/* Keyed: the dialog closes, clearing the host, before it confirms. */}
      <Show when={editor.asking()} keyed>
        {(host) => (
          <ConfirmDialog
            title={`Skip certificate checks for ${host}?`}
            body={`Bitwire won't check ${host}'s certificate. Downloads from it aren't protected against tampering.`}
            keep="Cancel"
            confirm="Skip checks"
            busy={message("settings-skipping")}
            isHeld={true}
            isFocusReturned={true}
            onClose={editor.cancel}
            onConfirm={() => editor.add(host)}
          />
        )}
      </Show>
    </Row>
  );
}

function HostList(props: { editor: HostEditor; label: string }) {
  return (
    <Show when={props.editor.hosts().length > 0} fallback={<p class="settings-empty">No hosts.</p>}>
      <ul class="setting-host-list" aria-label={props.label}>
        <For each={props.editor.hosts()}>
          {(host) => (
            <li>
              <span class="setting-host">{host}</span>
              <Button disabled={!props.editor.isEditable()} label={`Remove ${host}`} onClick={() => props.editor.remove(host)}>
                Remove
              </Button>
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}

function AddHost(props: { editor: HostEditor }) {
  const editor = () => props.editor;
  // The confirmation takes the focus at once; without this, the same Enter
  // would press its Cancel button.
  const askOnEnter = (event: KeyboardEvent) => {
    if (event.key === "Enter" && !isComposingKey(event)) {
      event.preventDefault();
      editor().ask();
    }
  };
  return (
    <div class="setting-host-add">
      <input
        class="bw-input"
        type="text"
        spellcheck={false}
        placeholder="Host name or IP address"
        aria-label="Host to add"
        aria-invalid={editor().problem() !== undefined}
        aria-describedby={editor().problem() === undefined ? undefined : MESSAGE_ID}
        disabled={!editor().isEditable()}
        value={editor().text()}
        onInput={(event) => editor().setText(event.currentTarget.value)}
        onKeyDown={askOnEnter}
      />
      <Button disabled={!editor().isEditable()} onClick={editor().ask}>
        Add…
      </Button>
    </div>
  );
}
