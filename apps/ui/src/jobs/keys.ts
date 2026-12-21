// What a key does in the job list (FEATURES §5 "Selection and keyboard").

export interface KeyInput {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
}

export type KeyIntent =
  | { type: "move"; step: -1 | 1; extend: boolean }
  | { type: "select-all" }
  | { type: "space" }
  | { type: "enter" }
  | { type: "reveal" }
  | { type: "copy" }
  | { type: "edit" }
  | { type: "remove" }
  | { type: "menu" };

/** `undefined` for keys the list leaves alone. */
export function keyIntent(input: KeyInput, isMac: boolean): KeyIntent | undefined {
  const hasToggleKey = isMac ? input.metaKey : input.ctrlKey;
  switch (input.key) {
    case "ArrowDown":
      return { type: "move", step: 1, extend: input.shiftKey };
    case "ArrowUp":
      return { type: "move", step: -1, extend: input.shiftKey };
    case "a":
      return hasToggleKey ? { type: "select-all" } : undefined;
    case " ":
      return { type: "space" };
    case "r":
      return hasToggleKey ? { type: "reveal" } : undefined;
    case "c":
      return hasToggleKey ? { type: "copy" } : undefined;
    case "e":
      return hasToggleKey ? { type: "edit" } : undefined;
    case "Delete":
      return { type: "remove" };
    case "Backspace":
      return isMac ? { type: "remove" } : undefined;
    case "ContextMenu":
      return { type: "menu" };
    case "F10":
      return input.shiftKey ? { type: "menu" } : undefined;
    case "Enter":
      return { type: "enter" };
    default:
      return undefined;
  }
}
