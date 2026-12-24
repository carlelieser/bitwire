import type { KeyName } from "./hypervisor.ts";

/** X11 keysyms for the named keys the harness presses; a letter or digit is its own ASCII code. */
const NAMED: Record<string, number> = {
  ctrl: 0xffe3,
  shift: 0xffe1,
  alt: 0xffe9,
  meta: 0xffeb,
  ret: 0xff0d,
  esc: 0xff1b,
  tab: 0xff09,
  backspace: 0xff08,
  delete: 0xffff,
  home: 0xff50,
  left: 0xff51,
  up: 0xff52,
  right: 0xff53,
  down: 0xff54,
  pgup: 0xff55,
  pgdn: 0xff56,
  end: 0xff57,
  spc: 0x20,
  minus: 0x2d,
  equal: 0x3d,
  bracket_left: 0x5b,
  bracket_right: 0x5d,
  semicolon: 0x3b,
  apostrophe: 0x27,
  grave_accent: 0x60,
  backslash: 0x5c,
  comma: 0x2c,
  dot: 0x2e,
  slash: 0x2f,
};
const FIRST_FUNCTION_KEY = 0xffbe;

/** The keysym a VNC server takes for a key the harness names by its QEMU qcode. */
export function keysymFor(key: KeyName): number {
  if (/^[a-z0-9]$/.test(key)) return key.charCodeAt(0);
  const functionKey = /^f([1-9]|1[0-2])$/.exec(key);
  if (functionKey) return FIRST_FUNCTION_KEY + Number(functionKey[1]) - 1;
  const keysym = NAMED[key];
  if (keysym === undefined) throw new Error(`no keysym for key ${JSON.stringify(key)}`);
  return keysym;
}
