// Bypass (FEATURES F-5.1, Proxies): the hosts that skip the proxy, one per line.

import { createEffect, on } from "solid-js";

import { isComposingKey } from "../../components/composition";
import { message, sentence } from "../../i18n";
import { createDraft } from "../draft";
import type { EngineSettingsStore } from "../engine";
import { Row } from "../Row";
import { bypassEntries } from "./check";
import type { ProxyState } from "./state";

const BYPASS = "proxy.bypass";
const MESSAGE_ID = `${BYPASS}-message`;

const isMac = () => /mac/i.test(navigator.platform);
const savesWith = () => (isMac() ? "⌘Enter" : "Ctrl+Enter");

/** Enter adds a line in a text area, so the typed text is saved with ⌘Enter on macOS and Ctrl+Enter elsewhere. */
const isSaveKey = (event: KeyboardEvent) => event.key === "Enter" && (isMac() ? event.metaKey : event.ctrlKey);

export function BypassSetting(props: { engine: EngineSettingsStore; state: ProxyState; label: string }) {
  const listed = () => props.state.keys()?.bypass ?? [];
  const draft = createDraft({
    current: () => listed().join("\n"),
    check: bypassEntries,
    send: async (entries: string[]) => {
      if (entries.join("\n") !== listed().join("\n")) {
        await props.state.save({ [BYPASS]: entries });
      }
      return props.state.unsentOf("bypass");
    },
    supersededText: () => sentence("settings-superseded-area", { key: savesWith() }),
  });
  createEffect(on(props.engine.resets, draft.clear, { defer: true }));
  const problem = () => draft.problem() ?? props.state.problemOf("bypass");
  const fixedBy = () => props.engine.fixedBy(BYPASS);
  return (
    <Row label={props.label} messageId={MESSAGE_ID} problem={problem()} note={message("settings-proxy-bypass-help")} fixedBy={fixedBy()}>
      <textarea
        class="bw-input setting-bypass"
        rows={5}
        spellcheck={false}
        aria-label={props.label}
        aria-invalid={problem() !== undefined}
        aria-describedby={MESSAGE_ID}
        disabled={!props.engine.isEditable(BYPASS)}
        value={draft.text()}
        onInput={(event) => (props.state.edited("bypass"), draft.edit(event.currentTarget.value))}
        onBlur={(event) => void draft.leave(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (isComposingKey(event)) {
            return;
          }
          if (isSaveKey(event)) {
            void draft.commit(event.currentTarget.value);
          } else if (event.key === "Escape") {
            draft.clear();
            props.state.edited("bypass");
          }
        }}
      />
    </Row>
  );
}
