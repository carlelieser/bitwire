// The Limits section's settings (FEATURES §5 "Settings"): the download limit
// and the presets the tray and the status bar offer.

import { For, Show } from "solid-js";

import { Button } from "../components";
import { isComposingKey } from "../components/composition";
import { RateField } from "../limits/RateField";
import { formatRate } from "../limits/rate";
import { settingRate } from "../limits/rateDraft";
import { createDownloadLimit, DOWNLOAD } from "./downloadLimit";
import type { EngineSettingsStore } from "./engine";
import { fromFile } from "./hosts";
import { createPresetEditor, type PresetEditor, PRESETS } from "./presets";
import { Row } from "./Row";

/** The limit as a person reads it, or the text the engine wrote when it is not a rate. */
function presetLabel(text: string): string {
  const rate = settingRate(text);
  return rate === null ? text : formatRate(rate);
}

export function DownloadLimitSetting(props: { engine: EngineSettingsStore; label: string }) {
  const limit = createDownloadLimit(props.engine);
  const messageId = `${DOWNLOAD}-message`;
  return (
    <Row label={props.label} messageId={messageId} problem={limit.problem()} note={fromFile(props.engine.view()?.sources?.[DOWNLOAD])} fixedBy={props.engine.fixedBy(DOWNLOAD)}>
      <RateField
        id={DOWNLOAD}
        label={props.label}
        draft={limit.draft()}
        disabled={!props.engine.isEditable(DOWNLOAD)}
        isInvalid={limit.problem() !== undefined}
        describedBy={messageId}
        onEdit={limit.edit}
        onCommit={(next) => void limit.commit(next)}
      />
    </Row>
  );
}

export function PresetsSetting(props: { engine: EngineSettingsStore; label: string }) {
  const editor = createPresetEditor(props.engine);
  const messageId = `${PRESETS}-message`;
  return (
    <Row label={props.label} messageId={messageId} problem={editor.problem()} note={fromFile(props.engine.view()?.sources?.[PRESETS])} fixedBy={props.engine.fixedBy(PRESETS)}>
      <div class="setting-hosts">
        <PresetList editor={editor} label={props.label} />
        <AddPreset editor={editor} messageId={messageId} />
      </div>
    </Row>
  );
}

function PresetList(props: { editor: PresetEditor; label: string }) {
  return (
    <Show when={props.editor.presets().length > 0} fallback={<p class="settings-empty">No presets.</p>}>
      <ul class="setting-host-list" aria-label={props.label}>
        <For each={props.editor.presets()}>
          {(preset, index) => (
            <li>
              <span class="setting-host numeric">{presetLabel(preset)}</span>
              <Button disabled={!props.editor.isEditable()} label={`Remove ${presetLabel(preset)}`} onClick={() => void props.editor.remove(index())}>
                Remove
              </Button>
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}

function AddPreset(props: { editor: PresetEditor; messageId: string }) {
  const editor = () => props.editor;
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Enter" && !isComposingKey(event)) {
      event.preventDefault();
      void editor().add();
    }
  };
  return (
    <div class="setting-host-add">
      <input
        class="bw-input numeric"
        type="text"
        spellcheck={false}
        placeholder="5 or 500k"
        aria-label="Preset to add"
        aria-invalid={editor().problem() !== undefined}
        aria-describedby={editor().problem() === undefined ? undefined : props.messageId}
        disabled={!editor().isEditable()}
        value={editor().text()}
        onInput={(event) => editor().setText(event.currentTarget.value)}
        onKeyDown={onKeyDown}
      />
      <Button disabled={!editor().isEditable()} onClick={() => void editor().add()}>
        Add
      </Button>
    </div>
  );
}
