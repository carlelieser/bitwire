// Names Windows reads as something other than a plain file, which the engine's
// sanitizer changes (crates/bw-core/src/filename.rs): the window checks a
// category's name against them as the engine does.

const DEVICES: ReadonlySet<string> = new Set(["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]);
/** `COM` or `LPT` and one digit, superscript one, two, and three among them. */
const NUMBERED_DEVICE = /^(COM|LPT)[0-9\u00b9\u00b2\u00b3]$/;

/** Whether Windows opens `name` as a device: `CON` and `CON.txt` alike, spaces before the dot ignored. */
export function isDeviceName(name: string): boolean {
  const stem = (name.split(".")[0] ?? "").trimEnd().toUpperCase();
  return DEVICES.has(stem) || NUMBERED_DEVICE.test(stem);
}
