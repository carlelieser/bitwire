// Mode (FEATURES F-5.1, Proxies): System, Manual, or None, with the lines P-47
// and P-118 rule under it.

import { Show } from "solid-js";

import { FieldMessage, SegmentedControl } from "../../components";
import type { ProxyMode } from "../../engine/rpc.gen";
import { message } from "../../i18n";
import type { EngineSettingsStore } from "../engine";
import { Row } from "../Row";
import type { ProxyState } from "./state";

const MODE_ID = "proxy.mode";
const HELP_ID = `${MODE_ID}-help`;
const UPDATES_ID = `${MODE_ID}-updates`;

/** The choices, read when the control is drawn. */
const modes = (): { value: ProxyMode; label: string }[] => [
  { value: "system", label: message("settings-proxy-mode-system") },
  { value: "manual", label: message("settings-proxy-mode-manual") },
  { value: "none", label: message("settings-proxy-mode-none") },
];

/** What the line under Mode says about the mode chosen; none for None. */
function modeNote(state: ProxyState): string | undefined {
  if (state.isMissing()) {
    return message("settings-proxy-manual-pending");
  }
  return state.shownMode() === "system" ? message("settings-proxy-system-unread") : undefined;
}

export function ModeSetting(props: { engine: EngineSettingsStore; state: ProxyState; label: string }) {
  const rowMessageId = `${MODE_ID}-message`;
  const noteId = `${MODE_ID}-note`;
  const fixedBy = () => props.engine.fixedBy(MODE_ID);
  const problem = () => props.state.problemOf("mode");
  const describedBy = () => {
    const rowMessage = problem() !== undefined || fixedBy() !== undefined ? rowMessageId : undefined;
    const note = modeNote(props.state) === undefined ? undefined : noteId;
    return [note, HELP_ID, UPDATES_ID, rowMessage].filter((id) => id !== undefined).join(" ");
  };
  return (
    <Row label={props.label} messageId={rowMessageId} problem={problem()} fixedBy={fixedBy()}>
      <SegmentedControl<ProxyMode>
        label={props.label}
        value={props.state.shownMode()}
        options={modes()}
        disabled={!props.engine.isEditable(MODE_ID)}
        describedBy={describedBy()}
        onChange={(next) => void props.state.choose(next)}
      />
      <Show when={modeNote(props.state)}>{(text) => <FieldMessage id={noteId} severity="info" text={text()} />}</Show>
      <FieldMessage id={HELP_ID} severity="info" text={message("settings-proxy-changes-apply")} />
      <FieldMessage id={UPDATES_ID} severity="info" text={message("settings-proxy-updates")} />
    </Row>
  );
}
