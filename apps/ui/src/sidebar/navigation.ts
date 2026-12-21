// Keyboard movement between sidebar items: ↑/↓ step, Home/End jump, and
// neither wraps. Enter or Space on an item selects it.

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
