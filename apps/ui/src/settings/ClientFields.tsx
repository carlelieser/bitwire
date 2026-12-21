// The controls for settings this app keeps for itself.

import { Show } from "solid-js";

import { Row } from "./Row";
import { SegmentedControl, Switch as Toggle } from "../components";
import type { ClientSettingsStore } from "./client";

const THEME_OPTIONS = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
] as const;

const DENSITY_OPTIONS = [
  { value: "comfortable", label: "Comfortable" },
  { value: "compact", label: "Compact" },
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

