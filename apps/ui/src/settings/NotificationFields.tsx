// The Notifications section (FEATURES §5 "Settings"): a switch per event,
// what the system allows, and a way to its own settings.

import { createResource, createSignal, Match, Switch as Branch } from "solid-js";

import { reason } from "../add/model";
import { Button, InlineAlert } from "../components";
import type { NotificationPermission } from "../notify/types";
import type { Shell } from "../shell";
import type { ClientSettingsStore } from "./client";
import { SwitchSetting } from "./ClientFields";
import { Row } from "./Row";

export type NotifySetting = "notifyFinished" | "notifyFailed" | "notifyAdded" | "notifyClipboard";

/** The notice for what the system allows; nothing when it allows all. */
export function PermissionNotice(props: { shell: Shell }) {
  const [permission] = createResource<NotificationPermission>(() => props.shell.notificationPermission());
  return (
    <Branch>
      <Match when={permission() === "denied"}>
        <InlineAlert severity="warning">Notifications are turned off for Bitwire in the system settings, so none will appear while the window is hidden.</InlineAlert>
      </Match>
      <Match when={permission() === "unknown"}>
        <InlineAlert severity="info">The system will ask whether Bitwire may show notifications the first time one is due.</InlineAlert>
      </Match>
    </Branch>
  );
}

export function NotificationSwitch(props: { client: ClientSettingsStore; label: string; setting: NotifySetting }) {
  return <SwitchSetting client={props.client} label={props.label} setting={props.setting} />;
}

export function SystemSettingsLink(props: { shell: Shell; label: string }) {
  const [problem, setProblem] = createSignal<string>();
  const open = () => props.shell.openNotificationSettings().then(() => setProblem(undefined), (error: unknown) => setProblem(reason(error)));
  return (
    <Row label="System" messageId="notification-settings-message" problem={problem()}>
      <Button onClick={() => void open()}>{props.label}</Button>
    </Row>
  );
}
