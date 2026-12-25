// Keyboard opens focus the first enabled item; a pointer leaves focus on the menu (DESIGN §4.5).

interface Opened {
  isKeyboard?: boolean;
}

interface Choosable {
  id: string;
  isDisabled?: boolean;
}

export function initialFocus(anchor: Opened | null, groups: readonly (readonly Choosable[])[]): string | undefined {
  if (anchor?.isKeyboard !== true) {
    return undefined;
  }
  return groups.flat().find((item) => item.isDisabled !== true)?.id;
}
