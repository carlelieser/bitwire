// A plugin's words as the client shows them (PLUGINS §7.5): as text, never
// markup, without the characters the rule for invisible characters removes
// (text/invisible.ts), and cut to a bound. A cut text ends with an ellipsis.

import { keep } from "../text/invisible";

const LINE_BREAKS = /[\r\u2028\u2029]/gu;

/** How many characters each kind of text keeps. */
export const TEXT_BOUNDS = {
  /** Labels, titles, choices, submit buttons, column headings. */
  label: 80,
  /** Field and group descriptions, a form's message, toasts. */
  prose: 500,
  /** `info` fields and the README. */
  long: 4_000,
  /** A metadata value in a column or panel. */
  value: 200,
  /** Text a field may hold. */
  input: 4_096,
} as const;

export type TextKind = keyof typeof TEXT_BOUNDS;

const ELLIPSIS = "…";

const unchanged = (text: string) => text;

/**
 * At most `max` characters, counted as code points; cut ones end with `…`,
 * after `clean` has left out what the cut parted from what it joins.
 */
export function bounded(text: string, max: number, clean = unchanged): string {
  const chars = [...text];
  return chars.length <= max ? text : `${clean(chars.slice(0, max - 1).join(""))}${ELLIPSIS}`;
}

/** The rule, sparing line feeds, for texts that run over lines. */
const keepLines = (text: string) => text.split("\n").map(keep).join("\n");

/**
 * The text cleaned and cut for its kind. A text far past any bound is cut
 * before it is scanned, so a megabyte string costs no more than its bound.
 */
export function shownText(raw: string, kind: TextKind): string {
  const max = TEXT_BOUNDS[kind];
  const head = raw.length > max * 4 ? raw.slice(0, max * 4) : raw;
  const isLines = kind === "prose" || kind === "long";
  const clean = isLines ? keepLines : keep;
  const text = clean(isLines ? head.replace(LINE_BREAKS, "\n") : head).trim();
  return bounded(head.length < raw.length ? `${text}${ELLIPSIS}` : text, max, clean);
}
