// Type, Host, and Port: the rows of a manual proxy (FEATURES F-5.1, Proxies).

import { createEffect, on } from "solid-js";

import { isComposingKey } from "../../components/composition";
import type { Problem } from "../../engine/errors";
import { message } from "../../i18n";
import { ChoiceSetting } from "../EngineFields";
import { createDraft } from "../draft";
import type { EngineSettingsStore } from "../engine";
import { Row } from "../Row";
import type { Checked } from "../values";
import { proxyHost, proxyPort } from "./check";
import type { ProxyState } from "./state";

interface FieldProps {
  engine: EngineSettingsStore;
  state: ProxyState;
  label: string;
}

/** The proxy's kinds, read when the list is drawn. */
const kinds = () => [
  { value: "http" as const, label: message("settings-proxy-kind-http") },
  { value: "https" as const, label: message("settings-proxy-kind-https") },
  { value: "socks5" as const, label: message("settings-proxy-kind-socks5") },
];

/** A Type the engine refused once a held send went out shows its refusal here, until the next change (P-159). */
export function TypeSetting(props: Pick<FieldProps, "state" | "label">) {
  return (
    <ChoiceSetting
      engine={props.state.heldEngine}
      setting="proxy.manual.type"
      label={props.label}
      options={kinds}
      refusal={props.state.problemOf("type")}
      onEdit={() => props.state.edited("type")}
    />
  );
}

interface TextFieldProps {
  label: string;
  messageId: string;
  text: string;
  problem: Problem | undefined;
  /** The row shows a message, a problem or what fixes the value, for the field to point to. */
  isDescribed: boolean;
  isDisabled: boolean;
  inputMode?: "numeric";
  onEdit: (text: string) => void;
  onCommit: (text: string) => void;
  onLeave: (text: string) => void;
  /** Esc: the value in force comes back. */
  onCancel: () => void;
}

/** A field whose text applies on Enter or on leaving it, with its message as its description. */
function TextField(props: TextFieldProps) {
  return (
    <input
      class="bw-input"
      type="text"
      inputmode={props.inputMode}
      spellcheck={false}
      aria-label={props.label}
      aria-invalid={props.problem !== undefined}
      aria-describedby={props.isDescribed ? props.messageId : undefined}
      disabled={props.isDisabled}
      value={props.text}
      onInput={(event) => props.onEdit(event.currentTarget.value)}
      onBlur={(event) => props.onLeave(event.currentTarget.value)}
      onKeyDown={(event) => {
        if (isComposingKey(event)) {
          return;
        }
        if (event.key === "Enter") {
          props.onCommit(event.currentTarget.value);
        } else if (event.key === "Escape") {
          props.onCancel();
        }
      }}
    />
  );
}

interface ManualFieldProps<Value> extends FieldProps {
  setting: "proxy.manual.host" | "proxy.manual.port";
  field: "host" | "port";
  current: () => string;
  check: (text: string) => Checked<Value>;
  inputMode?: "numeric";
}

function ManualField<Value extends string | number>(props: ManualFieldProps<Value>) {
  const draft = createDraft({
    current: props.current,
    check: props.check,
    send: async (value: Value) => {
      await props.state.saveManual({ [props.field]: value });
      return props.state.unsentOf(props.field);
    },
  });
  createEffect(on(props.engine.resets, draft.clear, { defer: true }));
  const problem = () => draft.problem() ?? props.state.problemOf(props.field);
  const messageId = `${props.setting}-message`;
  const fixedBy = () => props.engine.fixedBy(props.setting);
  const note = () => (props.field === "port" && props.state.isUnset() ? message("settings-proxy-manual-unset") : undefined);
  return (
    <Row label={props.label} messageId={messageId} problem={problem()} note={note()} fixedBy={fixedBy()}>
      <TextField
        label={props.label}
        messageId={messageId}
        text={draft.text()}
        problem={problem()}
        isDescribed={problem() !== undefined || note() !== undefined || fixedBy() !== undefined}
        isDisabled={!props.engine.isEditable(props.setting)}
        inputMode={props.inputMode}
        onEdit={(text) => (props.state.edited(props.field), draft.edit(text))}
        onCommit={(text) => void draft.commit(text)}
        onLeave={(text) => void draft.leave(text)}
        onCancel={() => (draft.clear(), props.state.discard(props.field))}
      />
    </Row>
  );
}

export function HostSetting(props: FieldProps) {
  return <ManualField {...props} setting="proxy.manual.host" field="host" current={props.state.hostText} check={proxyHost} />;
}

export function PortSetting(props: FieldProps) {
  return <ManualField {...props} setting="proxy.manual.port" field="port" current={props.state.portText} check={proxyPort} inputMode="numeric" />;
}
