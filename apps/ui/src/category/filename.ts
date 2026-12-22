// The name the engine saves a file under, which its category follows
// (crates/bw-core/src/filename.rs `sanitize`): the last path component,
// without control or bidi-override characters, leading whitespace, or
// trailing dots and whitespace, in at most 255 bytes; `download` when
// nothing is left. The engine also prefixes a Windows device name with `_`,
// which changes no extension, so it is left out.

const FALLBACK = "download";
const MAX_NAME_BYTES = 255;
const HIDDEN = /[\p{Cc}\u202a-\u202e\u2066-\u2069]/gu;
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
  const last = suggested.split(/[/\\]/).pop() ?? "";
  const visible = trimName(last.replace(HIDDEN, "").normalize("NFC"));
  const cut = trimName(cutToBytes(visible, MAX_NAME_BYTES));
  return cut === "" ? FALLBACK : cut;
}
