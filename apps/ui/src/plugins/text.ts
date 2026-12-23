// A plugin's words as the client shows them (PLUGINS §7.5): as text, never
// markup, without characters that draw nothing or reorder what follows, and
// cut to a bound. A cut text ends with an ellipsis.

/** Invisible formatting, controls, and line and paragraph separators. */
const UNSHOWN = /[\p{Cf}\p{Cc}\p{Cs}\p{Zl}\p{Zp}]/gu;

/** The same, sparing line feeds, for texts that run over lines. */
const UNSHOWN_IN_LINES = /[\p{Cf}\p{Cs}\u0000-\u0009\u000B-\u001F\u007F-\u009F]/gu;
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

/** At most `max` characters, counted as code points; cut ones end with `…`. */
export function bounded(text: string, max: number): string {
  const chars = [...text];
  return chars.length <= max ? text : `${chars.slice(0, max - 1).join("")}${ELLIPSIS}`;
}

/**
 * The text cleaned and cut for its kind. A text far past any bound is cut
 * before it is scanned, so a megabyte string costs no more than its bound.
 */
export function shownText(raw: string, kind: TextKind): string {
  const max = TEXT_BOUNDS[kind];
  const head = raw.length > max * 4 ? raw.slice(0, max * 4) : raw;
  const isLines = kind === "prose" || kind === "long";
  const clean = isLines ? head.replace(LINE_BREAKS, "\n").replace(UNSHOWN_IN_LINES, "") : head.replace(UNSHOWN, "");
  const text = clean.trim();
  return head.length < raw.length ? bounded(`${text}${ELLIPSIS}`, max) : bounded(text, max);
}
