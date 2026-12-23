// Names Windows reads as something other than a plain file, which the engine's
// sanitizer changes (crates/bw-core/src/filename.rs), devices and 8.3 short
// names: the window checks a category's name against them as the engine does.

const DEVICES: ReadonlySet<string> = new Set(["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]);
/** `COM` or `LPT` and one digit, superscript one, two, and three among them. */
const NUMBERED_DEVICE = /^(COM|LPT)[0-9\u00b9\u00b2\u00b3]$/;

/** Whether Windows opens `name` as a device: `CON` and `CON.txt` alike, spaces before the dot ignored. */
export function isDeviceName(name: string): boolean {
  const stem = (name.split(".")[0] ?? "").trimEnd().toUpperCase();
  return DEVICES.has(stem) || NUMBERED_DEVICE.test(stem);
}

/** One to six characters of any script, then `~` and digits. */
const ALIAS_STEM = /^.{1,6}~[0-9]+$/su;
const MAX_ALIAS_EXTENSION = 3;

/** Whether `name` has the form of a short name Windows makes for a long one (`REPORT~1.PDF`, `RÉSUM~1.TXT`): its stem before the last dot one to six characters, `~`, and digits; its extension at most three characters. */
export function isShortName(name: string): boolean {
  const dot = name.lastIndexOf(".");
  const stem = dot < 0 ? name : name.slice(0, dot);
  const extension = dot < 0 ? "" : name.slice(dot + 1);
  return [...extension].length <= MAX_ALIAS_EXTENSION && ALIAS_STEM.test(stem);
}
