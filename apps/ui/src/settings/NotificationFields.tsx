// The Notifications section (FEATURES §5 "Settings"): a switch per event,
// what the system allows, and a way to its own settings.

import { createSignal, Show } from "solid-js";

import { reasonOf } from "../engine/errors";
import { Button, InlineAlert } from "../components";
import { permissionMessage } from "../notify/permissionMessage";
import type { Shell } from "../shell";
import { createAsked, type OnForward, windowForward } from "./asked";
import type { ClientSettingsStore } from "./client";
import { SwitchSetting } from "./ClientFields";
import { Row } from "./Row";

export type NotifySetting = "notifyFinished" | "notifyFailed" | "notifyAdded" | "notifyClipboard";

/** The notice for what the system allows, asked again each time the window comes forward; nothing when it allows all or does not say. */
export function PermissionNotice(props: { shell: Pick<Shell, "notificationPermission">; onForward?: OnForward }) {
  const permission = createAsked(() => props.shell.notificationPermission(), () => true, props.onForward ?? windowForward);
  return <Show when={permissionMessage(permission())}>{(message) => <InlineAlert severity={message().severity}>{message().text}</InlineAlert>}</Show>;
}

export function NotificationSwitch(props: { client: ClientSettingsStore; label: string; setting: NotifySetting }) {
  return <SwitchSetting client={props.client} label={props.label} setting={props.setting} />;
}

export function SystemSettingsLink(props: { shell: Shell; label: string }) {
  const [problem, setProblem] = createSignal<string>();
  const open = () => props.shell.openNotificationSettings().then(() => setProblem(undefined), (error: unknown) => setProblem(reasonOf(error)));
  return (
    <Row label="System" messageId="notification-settings-message" problem={problem()}>
      <Button onClick={() => void open()}>{props.label}</Button>
    </Row>
  );
}
