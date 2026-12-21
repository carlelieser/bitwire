// Which key presses in the add dialog add the downloads (FEATURES §5 "Add dialog").

export interface KeyPress {
  key: string;
  /** ⌘ on macOS, Ctrl elsewhere. */
  isModified: boolean;
  /** The element the key went to. */
  target: { tagName: string };
}

/** Enter adds from anywhere but a button, which Enter presses; ⌘/Ctrl+Enter adds from a button too; a links box takes Enter as a new line only with the modifier. */
export function addsOnKey(press: KeyPress): boolean {
  if (press.key !== "Enter") {
    return false;
  }
  if (press.isModified) {
    return true;
  }
  return press.target.tagName !== "TEXTAREA" && press.target.tagName !== "BUTTON";
}
