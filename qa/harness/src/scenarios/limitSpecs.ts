import type { CheckSpec } from "../run/recorder.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const BAR = "FEATURES §F-5.1 Status bar";
const LIMITS = "FEATURES §F-2.4";
const TRAY = "FEATURES §F-5.1 Tray and menu bar, Speed limit";
const ACCEPT = `${LIMITS}, Accept: "with a 10 MB/s global cap, measured rate over 30 s is within ±3%; a changed limit takes effect within 1 s."`;

/** QA-LIM-01's checks: the status bar's speed limit control, the limit holding, the tray's submenu and Custom… window. */
export const LIM = {
  start: spec("1.1", [`${BAR}: "The control reads \\"Speed limit: 5 MB/s\\" or \\"Speed limit: Unlimited\\""`, 'ARCHITECTURE §12.4 Configuration, `limits.download`: default "unlimited"'], "on a new data folder the control reads Speed limit: Unlimited", "S3"),
  choices: spec("1.2", [`${BAR}: "Clicking the speed limit control opens a popover with **Unlimited**, the presets from Settings → Limits, and a custom value"`, `${BAR}: "The popover lists **Unlimited** and the presets as one choice among several, the one in effect checked, with the arrow keys moving between them"`, 'FEATURES §F-5.1 Settings, Limits, Presets: default "1, 5, 10 MB/s"'], "choices Unlimited, 1 MB/s, 5 MB/s, 10 MB/s; Unlimited checked; the Down arrow moves focus from Unlimited to 1 MB/s", "S3"),
  preset: spec("1.3", [`${BAR}: "A choice closes the popover."`, `${BAR}: "the change applies within 1 s (F-2.4)"`, `${BAR}: "The control follows \`engine.limits\`."`], "after clicking 5 MB/s: the popover closed, the control reads Speed limit: 5 MB/s within 1 s, the engine's limits.download is 5 MB", "S2"),
  custom: spec("1.4", [`${BAR}: "below them a **Custom** field takes a number and KB/s or MB/s, as the tray's **Custom…** window does, and **Set limit** (or Enter) applies it."`, `${LIMITS}: "A rate is shown in the largest of GB/s, MB/s, KB/s that holds it, to one decimal, none shown for a whole number: \\"5 MB/s\\", \\"1.5 MB/s\\""`], "1.5 with MB/s and Enter: the control reads Speed limit: 1.5 MB/s within 1 s and the popover closes; reopened, no choice is checked", "S2"),
  refused: spec("1.5", [`${BAR}: "when it refuses the custom value, the popover stays open and the reason shows under the field"`, 'FEATURES §F-5.1 Settings, Limits, Refused speed limits, `outOfRange`: "Enter a speed from {min} to {max}."', `${LIMITS}: "A limit is per second, 1 KB/s to 100 GB/s."`], "200000 MB/s: the popover stays open, under the field \"Enter a speed from 1 KB/s to 100 GB/s.\", the field marked invalid, the limit still 1.5 MB/s", "S3"),
  accept: spec("2.1", [ACCEPT], "with a 10 MB/s cap the rate over 30 s is 9.7–10.3 MB/s (BLOCKED when the guest's link carries less than 10.3 MB/s unlimited)", "S2"),
  held: spec("2.2", [ACCEPT], "with a 2 MB/s cap, which the guest's link can carry, the rate over 30 s is 1.94–2.06 MB/s", "S2"),
  changed: spec("2.3", [ACCEPT, `${BAR}: "the change applies within 1 s (F-2.4)"`], "after choosing 1 MB/s in the popover: the control reads Speed limit: 1 MB/s within 1 s, and the rate from 1 s to 11 s after the click is 0.97–1.03 MB/s", "S2"),
  trayMenu: spec("3.1", [`${TRAY}: "**Speed limit ▸**: **Unlimited**, the presets from Settings → Limits, **Custom…** (small window with a number field and KB/s or MB/s); the active choice is checked."`], "with 1 MB/s in effect the submenu lists Unlimited, 1 MB/s, 5 MB/s, 10 MB/s, Custom…, and only 1 MB/s is checked", "S3"),
  trayChoice: spec("3.2", [`${TRAY}: "A choice calls \`engine.setLimits\`"`, `${TRAY}: "The menu follows \`engine.limits\`"`, 'P-123 as P-133 amends it: "within 100 ms, never two checked after a change from elsewhere, and one checked within 100 ms of a click"', `${BAR}: "The control follows \`engine.limits\`."`], "after 10 MB/s is clicked in the tray menu: the menu, read from the click for 2 s, has only 10 MB/s checked within 100 ms of it and never two checked after that (two before it are accepted, P-133); the status bar reads Speed limit: 10 MB/s within 1 s", "S3"),
  window: spec("3.3", [`${TRAY}: "**Custom…** opens a window of its own, 360 pt wide and 230 pt high, in front, one at a time. It holds a number field, taking decimals, and a KB/s or MB/s choice, starting from the limit in effect; **Set limit** or Enter applies it and closes the window"`, `${TRAY}: "**Custom…** is the one checked while the limit in effect is none of the presets."`, "P-123 as P-133 amends it: a change from elsewhere (this window) never shows two checked"], "a 360 × 230 window opens with 10 and MB/s; 2.5 and Enter close it; the status bar reads Speed limit: 2.5 MB/s within 1 s; the tray menu, read from then for 2 s, has only Custom… checked within 100 ms and never two limits checked", "S3"),
  trayCli: spec("3.4", [`${TRAY}: "The menu follows \`engine.limits\`"`, 'FEATURES §F-5.2: "`bitwire limit 10M              # global`"', 'P-123 as P-133 amends it: "never two checked after a change from elsewhere"; Engineering Lead A asked for the CLI case on PR #513'], "with the Speed limit submenu open, `bitwire limit 5M`: the menu, read from the command's return for 2 s, has only 5 MB/s checked within 100 ms and never two checked; the status bar reads Speed limit: 5 MB/s within 1 s", "S3"),
  schedule: spec("3.5", ['FEATURES §5 Settings: "The scheduler is not built yet: until it is, … Settings → Limits has one speed limit with no times of day"'], "a limit changed by a schedule, with the submenu open, never shows two checked (the scheduler is not built)", "S3"),
  onScreen: spec("3.6", [`${TRAY}: "the active choice is checked"`, "PM, for PR #513: QA drives the real app on screen; a step the real tray menu could not be opened for is not verified on screen"], "at 3.1 to 3.4 the real tray menu opened with one right click on its icon (a left click toggles the window on GNOME, the Architect on #552), and the pictures show the checked item", "S3"),
  away: spec("4.1", [`${BAR}: "is disabled while the engine is away"`], "while the engine-stopped banner shows, the control is disabled", "S3"),
};

export const PRESETS = ["Unlimited", "1 MB/s", "5 MB/s", "10 MB/s"];

/** Bytes per second for the engine's `limits.download` as `settings.get` gives it: a number, or text such as "5MB"; `null` for none. */
export function bytesOfSetting(value: unknown): number | null | undefined {
  if (value === null || value === "unlimited") return null;
  if (typeof value === "number") return value;
  const match = typeof value === "string" ? /^(\d+(?:\.\d+)?)\s*(K|M|G)?B?(?:\/s)?$/i.exec(value.trim()) : null;
  if (!match) return undefined;
  const scale = { K: 1e3, M: 1e6, G: 1e9 }[(match[2] ?? "").toUpperCase() as "K" | "M" | "G"] ?? 1;
  return Math.round(Number(match[1]) * scale);
}
