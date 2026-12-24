// The name the engine saves a file under, which its category follows
// (crates/bw-core/src/filename.rs `sanitize`): without the characters the
// rule for invisible characters removes (`keep`, on the name as given), the
// last path component, in NFC, without leading whitespace or trailing dots
// and whitespace, in at most 255 bytes, the rule run again until nothing
// changes, at most 8 times, past which the name is `download`; `download`
// when nothing is left. The engine also prefixes a Windows device name with
// `_` and turns the `~` of a name shaped like a Windows short name into `_`,
// which change no extension, so they are left out.

import { keep } from "../text/invisible";

const FALLBACK = "download";
const MAX_NAME_BYTES = 255;
const MAX_PASSES = 8;
const LEADING = /^\p{White_Space}+/u;
const TRAILING = /[.\p{White_Space}]+$/u;
const encoder = new TextEncoder();

function trimName(name: string): string {
  return name.replace(LEADING, "").replace(TRAILING, "");
}

/** The longest start of `text` within the limit that ends on a whole character. */
function cutToBytes(text: string, limit: number): string {
  let used = 0;
  let end = 0;
  for (const character of text) {
    used += encoder.encode(character).length;
    if (used > limit) {
      break;
    }
    end += character.length;
  }
  return text.slice(0, end);
}

/** The name the engine saves a file suggested as `suggested` under. */
export function sanitizeName(suggested: string): string {
  let name = suggested;
  for (let passes = 0; passes < MAX_PASSES; passes += 1) {
    const again = once(name);
    if (again === name) {
      return name;
    }
    name = again;
  }
  if (import.meta.env.DEV) {
    throw new Error(`sanitizeName: ${JSON.stringify(suggested)} still changes after ${MAX_PASSES} passes`);
  }
  return FALLBACK;
}

/** The engine's rule once; it runs again until nothing changes, so a cut never leaves a joiner parted from what it joins. */
function once(suggested: string): string {
  const last = keep(suggested).split(/[/\\]/).pop() ?? "";
  const cut = cutToBytes(trimName(last.normalize("NFC")), MAX_NAME_BYTES);
  return cut === "" ? FALLBACK : cut;
}
