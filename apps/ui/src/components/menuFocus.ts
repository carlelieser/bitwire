// Where focus lands when a menu opens: on the first enabled item when the
// keyboard opened it, on the menu itself when a pointer did (DESIGN §4.5).

interface Opened {
  isKeyboard?: boolean;
}

interface Choosable {
  id: string;
  isDisabled?: boolean;
}

/** The id of the item to focus, or `undefined` to leave focus on the menu. */
export function initialFocus(anchor: Opened | null, groups: readonly (readonly Choosable[])[]): string | undefined {
  if (anchor?.isKeyboard !== true) {
    return undefined;
  }
  return groups.flat().find((item) => item.isDisabled !== true)?.id;
}
