export interface KeyPress {
  key: string;
  /** ⌘ on macOS, Ctrl elsewhere. */
  isModified: boolean;
  /** The element the key went to. */
  target: { tagName: string };
}

/** A button takes Enter as a press; a links box takes Enter as a new line, so only the modifier adds from either. */
export function addsOnKey(press: KeyPress): boolean {
  if (press.key !== "Enter") {
    return false;
  }
  if (press.isModified) {
    return true;
  }
  return press.target.tagName !== "TEXTAREA" && press.target.tagName !== "BUTTON";
}
