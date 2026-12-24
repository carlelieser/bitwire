import type { ControlView, SectionView, SettingView } from "../../app/settings.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { engineOf } from "./jobs.ts";

/** One documented row: the control values and the words its row must show on a new install. */
export type DefaultRow = { label: string; shown: string; values?: string[]; texts?: string[] };

export type DefaultSection = { label: string; docRefs: string[]; rows: DefaultRow[] };

const SETTINGS = "FEATURES §F-5.1 Settings";
const OFF = ["false"];
const ON = ["true"];

/** The defaults FEATURES documents for the sections main has built; rows docs/TODO.md names as waiting are left out. */
export const DEFAULT_SECTIONS: DefaultSection[] = [
  {
    label: "General",
    docRefs: [
      `${SETTINGS}, General: "Download folder | Path, **Choose…** | OS Downloads folder"; "Sort into category folders | Switch | Off"; "Skip the add dialog | Switch | Off"; "Clipboard monitor | Switch; when on, an extension tag list | Off"; "Check for updates automatically | Switch, channel select (Stable, Beta), **Check now** with result text under it | On, Stable"`,
      'docs/TODO.md Settings window: "General: open at login, language"',
    ],
    rows: [
      { label: "Download folder", shown: "the OS Downloads folder", texts: ["/home/qa/Downloads"] },
      { label: "Sort into category folders", shown: "Off", values: OFF },
      { label: "Skip the add dialog", shown: "Off", values: OFF },
      { label: "Clipboard monitor", shown: "Off", values: OFF },
      { label: "Check for updates automatically", shown: "On", values: ON },
      { label: "Update channel", shown: "Stable", values: ["Stable"] },
    ],
  },
  {
    label: "Appearance",
    docRefs: [`${SETTINGS}, Appearance: "Theme | Segmented: System, Light, Dark | System"; "Density | Segmented: Comfortable, Compact | Comfortable"`],
    rows: [
      { label: "Theme", shown: "System", values: ["System"] },
      { label: "Density", shown: "Comfortable", values: ["Comfortable"] },
    ],
  },
  {
    label: "Notifications",
    docRefs: [`${SETTINGS}, Notifications: "a switch per event, all on by default — Download finished, Download failed, Added while the window is hidden, Clipboard link detected"`],
    rows: ["Download finished", "Download failed", "Added while the window is hidden", "Clipboard link detected"].map((label) => ({ label, shown: "On", values: ON })),
  },
  {
    label: "Downloads",
    docRefs: [
      `${SETTINGS}, Downloads: "When a file already exists | Select: Rename, Overwrite, Skip, Fail | Rename"; "Look for published checksums | Switch | Off"; "Clear completed | Button, confirmation dialog"`,
      'docs/TODO.md Settings window: "Downloads: history retention; only **When a file already exists**, **Look for published checksums** and **Clear completed** are there"',
    ],
    rows: [
      { label: "When a file already exists", shown: "Rename", values: ["Rename"] },
      { label: "Look for published checksums", shown: "Off", values: OFF },
      { label: "Clear completed", shown: "a button", texts: ["Clear completed"] },
    ],
  },
  {
    label: "Connections",
    docRefs: [
      `${SETTINGS}, Connections: "Per download | Stepper | 1–32 | 8"; "Per server | Stepper | 1–64 | 16"; "Total | Stepper | 1–256 | 64"; "Smallest segment | Select: 256 KiB, 512 KiB, 1 MiB, 4 MiB, 16 MiB | — | 1 MiB"; "Silent server timeout | Duration | … | 30 s"; "Show stalled after | Duration | … | 10 s"; "Retries per source | Stepper | 0–50 | 10"; "Longest requested wait | Duration | 1 s – 24 h | 1 h"`,
      `${SETTINGS}, Connections: "A Duration control is a stepper and a unit select (sec, min, hr; …)"`,
    ],
    rows: [
      { label: "Per download", shown: "8", values: ["8"] },
      { label: "Per server", shown: "16", values: ["16"] },
      { label: "Total", shown: "64", values: ["64"] },
      { label: "Smallest segment", shown: "1 MiB", values: ["1 MiB"] },
      { label: "Silent server timeout", shown: "30 sec", values: ["30", "sec"] },
      { label: "Show stalled after", shown: "10 sec", values: ["10", "sec"] },
      { label: "Retries per source", shown: "10", values: ["10"] },
      { label: "Longest requested wait", shown: "1 hr", values: ["1", "hr"] },
    ],
  },
  {
    label: "Limits",
    docRefs: [
      `${SETTINGS}, Limits: "Limit download speed | Switch, number, unit (KB/s, MB/s) | Off"; "Presets | Editable list; used by the tray and the status-bar popover | 1, 5, 10 MB/s"; "Yield to other apps | Switch: "Slows downloads when other apps need the network." | Off"`,
      `${SETTINGS}, Limits: "Presets lists each as "5 MB/s" with **Remove**, and a field with **Add**"`,
    ],
    rows: [
      { label: "Limit download speed", shown: "Off", values: OFF },
      { label: "Presets", shown: "1 MB/s, 5 MB/s, 10 MB/s", texts: ["1 MB/s", "5 MB/s", "10 MB/s"] },
      { label: "Yield to other apps", shown: 'Off, with "Slows downloads when other apps need the network."', values: OFF, texts: ["Slows downloads when other apps need the network."] },
    ],
  },
  {
    label: "Advanced",
    docRefs: [
      `${SETTINGS}, Advanced: "Reserve disk space up front | Select: Automatic, Always, Never | Automatic"; "If the server's file changes | Select: Restart, Fail, Keep going | Restart"; "Skip certificate checks for | Host list under an inline alert, warning: "Downloads from these hosts aren't protected against tampering."; see below | Empty"; "Stop engine when idle | Select: 5 min, 10 min, 30 min, Never | 10 min"; "Restart engine | Button"; "Data folder | Read-only path, **Reveal**"; "Reset all settings | Button, confirmation dialog"`,
      `${SETTINGS}, Advanced: "lists one host per row with **Remove**, or "No hosts." when empty"`,
      'docs/TODO.md Settings window: "Advanced: diagnostics, experimental flags"',
    ],
    rows: [
      { label: "Reserve disk space up front", shown: "Automatic", values: ["Automatic"] },
      { label: "If the server's file changes", shown: "Restart", values: ["Restart"] },
      { label: "Skip certificate checks for", shown: '"No hosts." under the tampering warning', texts: ["No hosts.", "Downloads from these hosts aren't protected against tampering."] },
      { label: "Stop engine when idle", shown: "10 min", values: ["10 min"] },
      { label: "Restart engine", shown: "a button", texts: ["Restart engine"] },
      { label: "Data folder", shown: "the data folder's path, with Reveal", texts: ["/home/qa/", "Reveal"] },
      { label: "Reset all settings", shown: "a button", texts: ["Reset all settings"] },
    ],
  },
];

/** What a control shows: a chosen radio shows its name, as a segmented control's chosen segment. */
function shownValue(control: ControlView): string {
  const isChosenRadio = control.kind.endsWith("radio") && control.value === "true";
  return isChosenRadio ? control.name : control.value;
}

function rowDifference(row: DefaultRow, setting: SettingView | undefined): string | undefined {
  if (!setting) return `${row.label}: no such row`;
  const shown = setting.controls.filter((control) => !control.kind.endsWith("radio") || control.value === "true").map(shownValue);
  const words = [setting.text, ...shown].join("\n");
  const lackingValues = (row.values ?? []).filter((value) => !shown.includes(value));
  const lackingTexts = (row.texts ?? []).filter((text) => !words.includes(text));
  if (lackingValues.length + lackingTexts.length === 0) return undefined;
  return `${row.label}: documented ${row.shown}; shows controls [${shown.join(" | ")}], text ${JSON.stringify(setting.text)}`;
}

/** Where the section as shown departs from its documented defaults; empty when it does not. */
export function differences(section: DefaultSection, view: SectionView): string[] {
  const found = section.rows.map((row) => rowDifference(row, view.settings.find((setting) => setting.label === row.label)));
  return found.filter((difference) => difference !== undefined);
}

/** A section as the window exposes it: each row's label and its controls' kind, name and value. */
export function describeSection(view: SectionView): string {
  const rows = view.settings.map((setting) => {
    const controls = setting.controls.map((control) => `${control.kind}${control.name ? ` "${control.name}"` : ""}=${JSON.stringify(control.value)}${control.isDisabled ? " (disabled)" : ""}`);
    return `- ${setting.label}: ${controls.join(", ")} · text ${JSON.stringify(setting.text)}`;
  });
  return `${view.heading}\n${rows.join("\n")}`;
}

/** The engine keys whose documented default has one plain value. */
const ENGINE_DEFAULTS: Record<string, unknown> = {
  "storage.sort_by_category": false,
  "clipboard.enabled": false,
  "update.check": true,
  "update.channel": "stable",
  "storage.conflict": "rename",
  "checksum.sidecar_discovery": false,
  "connections.per_job": 8,
  "connections.per_host": 16,
  "connections.global": 64,
  "retry.max_attempts": 10,
  "limits.auto": false,
};

/** Compares `settings.get` with the documented defaults; `shown` is the whole answer, for the record. */
export async function engineDifferences(context: ScenarioContext): Promise<{ differences: string[]; shown: string }> {
  const settings = await engineOf(context).settings();
  const wrong = Object.entries(ENGINE_DEFAULTS).filter(([key, value]) => settings[key] !== value);
  const differences = wrong.map(([key, value]) => `${key}: documented ${JSON.stringify(value)}, engine ${settings[key] === undefined ? "(absent)" : JSON.stringify(settings[key])}`);
  return { differences, shown: JSON.stringify(settings, null, 1) };
}
