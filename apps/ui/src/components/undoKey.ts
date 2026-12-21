// ⌘/Ctrl+Z runs the newest toast's **Undo** (FEATURES §5.1 "Confirmation
// dialogs"), except in a text field, where it undoes typing.

/** The label of every toast action that takes the last change back. */
export const UNDO = "Undo";

export interface UndoKeyInput {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  target: EventTarget | null;
}

export function isUndoKey(input: UndoKeyInput, isMac: boolean): boolean {
  const hasPrimary = isMac ? input.metaKey : input.ctrlKey;
  const isPlain = !input.shiftKey && !input.altKey;
  return input.key.toLowerCase() === "z" && hasPrimary && isPlain && !isTextField(input.target);
}

function isTextField(target: EventTarget | null): boolean {
  const element = target as Partial<HTMLElement> | null;
  const isTyped = element?.tagName === "INPUT" || element?.tagName === "TEXTAREA";
  return isTyped || element?.isContentEditable === true;
}
