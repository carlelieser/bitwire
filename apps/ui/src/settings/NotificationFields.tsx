// The Notifications section (FEATURES §5 "Settings"): a switch per event,
// what the system allows, and a way to its own settings.

import { createSignal, Match, Switch as Branch } from "solid-js";

import { reasonOf } from "../engine/errors";
import { Button, InlineAlert } from "../components";
import type { Shell } from "../shell";
import { createAsked, known, type OnForward, windowForward } from "./asked";
import type { ClientSettingsStore } from "./client";
import { SwitchSetting } from "./ClientFields";
import { Row } from "./Row";

export type NotifySetting = "notifyFinished" | "notifyFailed" | "notifyAdded" | "notifyClipboard";

export const PERMISSION_TEXTS = {
  denied: "Notifications are turned off for Bitwire in the system settings, so none will appear while the window is hidden.",
  unknown: "The system will ask whether Bitwire may show notifications the first time one is due.",
  failed: (why: string) => `Bitwire can't tell whether it may show notifications: ${why}`,
} as const;

/** The notice for what the system allows, asked again each time the window comes forward; nothing when it allows all or does not say. */
export function PermissionNotice(props: { shell: Pick<Shell, "notificationPermission">; onForward?: OnForward }) {
  const permission = createAsked(() => props.shell.notificationPermission(), () => true, props.onForward ?? windowForward);
  const failure = () => {
    const asked = permission();
    return asked.kind === "failed" ? asked.reason : undefined;
  };
  return (
    <Branch>
      <Match when={known(permission()) === "denied"}>
        <InlineAlert severity="warning">{PERMISSION_TEXTS.denied}</InlineAlert>
      </Match>
      <Match when={known(permission()) === "unknown"}>
        <InlineAlert severity="info">{PERMISSION_TEXTS.unknown}</InlineAlert>
      </Match>
      <Match when={failure()}>{(why) => <InlineAlert severity="warning">{PERMISSION_TEXTS.failed(why())}</InlineAlert>}</Match>
    </Branch>
  );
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
