// Keyboard movement between sidebar items: ↑/↓ step, Home/End jump, and
// neither wraps. Enter or Space on an item selects it. On a queue,
// Alt+↑/↓ moves it and Shift+F10 or the Menu key opens its menu.

export type NavKey = "ArrowUp" | "ArrowDown" | "Home" | "End";

const NAV_KEYS: readonly string[] = ["ArrowUp", "ArrowDown", "Home", "End"];

export function isNavKey(key: string): key is NavKey {
  return NAV_KEYS.includes(key);
}

/** The key of the item focus goes to, from `current`; the first when `current` is not in `keys`. */
export function moveFocus(keys: readonly string[], current: string, key: NavKey): string | undefined {
  const index = keys.indexOf(current);
  const target = {
    Home: 0,
    End: keys.length - 1,
    ArrowUp: index < 0 ? 0 : index - 1,
    ArrowDown: index < 0 ? 0 : index + 1,
  }[key];
  return keys[Math.min(keys.length - 1, Math.max(0, target))];
}

export type QueueKey = { type: "move"; step: -1 | 1 } | { type: "menu" };

/** What a key does on a queue item; `undefined` for keys that move focus or do nothing there. */
export function queueKey(input: Pick<KeyboardEvent, "key" | "altKey" | "shiftKey">): QueueKey | undefined {
  const isMenu = input.key === "ContextMenu" || (input.key === "F10" && input.shiftKey);
  if (isMenu) {
    return { type: "menu" };
  }
  if (!input.altKey) {
    return undefined;
  }
  const step = ({ ArrowUp: -1, ArrowDown: 1 } as const)[input.key as "ArrowUp" | "ArrowDown"];
  return step === undefined ? undefined : { type: "move", step };
}
