import { For, Show } from "solid-js";

import { Button, ConfirmDialog, InlineAlert } from "../components";
import { isComposingKey } from "../components/composition";
import { message } from "../i18n";
import type { EngineSettingsStore } from "./engine";
import { createHostEditor, fromFile, type HostEditor, INSECURE_HOSTS, risk, skipChecksBody } from "./hosts";
import { Row } from "./Row";

const MESSAGE_ID = `${INSECURE_HOSTS}-message`;


export function InsecureHostsSetting(props: { engine: EngineSettingsStore; label: string }) {
  const editor = createHostEditor(props.engine);
  return (
    <Row label={props.label} messageId={MESSAGE_ID} problem={editor.problem()} note={fromFile(props.engine.view()?.sources?.[INSECURE_HOSTS])} fixedBy={props.engine.fixedBy(INSECURE_HOSTS)}>
      <div class="setting-hosts">
        <InlineAlert severity="warning">{risk()}</InlineAlert>
        <HostList editor={editor} label={props.label} />
        <AddHost editor={editor} />
      </div>
      {/* Keyed: the dialog closes, clearing the host, before it confirms. */}
      <Show when={editor.asking()} keyed>
        {(host) => (
          <ConfirmDialog
            title={message("settings-skip-checks-title", { host })}
            body={skipChecksBody(host, navigator.platform)}
            keep={message("add-cancel")}
            confirm={message("settings-skip-checks-confirm")}
            busy={message("settings-skipping")}
            isHeld={true}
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
    <Show when={props.editor.hosts().length > 0} fallback={<p class="settings-empty">{message("settings-no-hosts")}</p>}>
      <ul class="setting-host-list" aria-label={props.label}>
        <For each={props.editor.hosts()}>
          {(host) => (
            <li>
              <span class="setting-host">{host}</span>
              <Button disabled={!props.editor.isEditable()} label={message("settings-remove-host", { host })} onClick={() => props.editor.remove(host)}>
                {message("settings-remove")}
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
        placeholder={message("settings-host-placeholder")}
        aria-label={message("settings-host-to-add")}
        aria-invalid={editor().problem() !== undefined}
        aria-describedby={editor().problem() === undefined ? undefined : MESSAGE_ID}
        disabled={!editor().isEditable()}
        value={editor().text()}
        onInput={(event) => editor().setText(event.currentTarget.value)}
        onKeyDown={askOnEnter}
      />
      <Button disabled={!editor().isEditable()} onClick={editor().ask}>
        {message("settings-add-dots")}
      </Button>
    </div>
  );
}
