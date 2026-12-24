import type { KeyName } from "./hypervisor.ts";

const UNSHIFTED: Record<string, KeyName> = {
  " ": "spc",
  "-": "minus",
  "=": "equal",
  "[": "bracket_left",
  "]": "bracket_right",
  ";": "semicolon",
  "'": "apostrophe",
  "`": "grave_accent",
  "\\": "backslash",
  ",": "comma",
  ".": "dot",
  "/": "slash",
  "\n": "ret",
  "\t": "tab",
};

const SHIFTED: Record<string, KeyName> = {
  "!": "1",
  "@": "2",
  "#": "3",
  $: "4",
  "%": "5",
  "^": "6",
  "&": "7",
  "*": "8",
  "(": "9",
  ")": "0",
  _: "minus",
  "+": "equal",
  "{": "bracket_left",
  "}": "bracket_right",
  ":": "semicolon",
  '"': "apostrophe",
  "~": "grave_accent",
  "|": "backslash",
  "<": "comma",
  ">": "dot",
  "?": "slash",
};

/** The chord a US keyboard needs for one character, as QEMU qcodes. */
export function chordFor(character: string): KeyName[] {
  if (/^[a-z0-9]$/.test(character)) return [character];
  if (/^[A-Z]$/.test(character)) return ["shift", character.toLowerCase()];
  const plain = UNSHIFTED[character];
  if (plain) return [plain];
  const shifted = SHIFTED[character];
  if (shifted) return ["shift", shifted];
  throw new Error(`no US-keyboard key for character ${JSON.stringify(character)}`);
}
