import { Show } from "solid-js";

import { Row } from "./Row";
import { message } from "../i18n";
import { SegmentedControl, Switch as Toggle } from "../components";
import type { ClientSettingsStore } from "./client";

const THEME_OPTIONS = [
  { value: "system", label: message("settings-theme-system") },
  { value: "light", label: message("settings-theme-light") },
  { value: "dark", label: message("settings-theme-dark") },
] as const;

const DENSITY_OPTIONS = [
  { value: "comfortable", label: message("settings-density-comfortable") },
  { value: "compact", label: message("settings-density-compact") },
] as const;

export function AppearanceChoice(props: { client: ClientSettingsStore; label: string; setting: "theme" | "density" }) {
  return (
    <Row label={props.label} messageId={`${props.setting}-message`}>
      <Show
        when={props.setting === "theme"}
        fallback={<SegmentedControl label={props.label} value={props.client.settings().density} options={DENSITY_OPTIONS} onChange={(density) => props.client.patch({ density })} />}
      >
        <SegmentedControl label={props.label} value={props.client.settings().theme} options={THEME_OPTIONS} onChange={(theme) => props.client.patch({ theme })} />
      </Show>
    </Row>
  );
}

export function SwitchSetting(props: { client: ClientSettingsStore; label: string; setting: "showSpeed" | "alwaysInDock" | "skipAddDialog" | "notifyFinished" | "notifyFailed" | "notifyAdded" | "notifyClipboard" }) {
  return (
    <Row label={props.label} messageId={`${props.setting}-message`}>
      <Toggle label={props.label} isOn={props.client.settings()[props.setting]} onChange={(isOn) => props.client.patch({ [props.setting]: isOn })} />
    </Row>
  );
}

