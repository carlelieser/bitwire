// The one rule for invisible characters (ARCHITECTURE §12.3), as the engine
// applies it (crates/bw-core/src/text/invisible.rs): every character of
// general category Cc, Cf, Zl, or Zp is removed, except a zero-width
// non-joiner where RFC 5892 Appendix A.1 allows it, a zero-width joiner
// after a virama (A.2) or inside an emoji ZWJ sequence (UAX #29 GB11), and
// the tags of a flag tag sequence (UTS #51 ED-14a on U+1F3F4, alone or followed by U+FE0F) shaped as a
// subdivision id. Lone surrogates, which no engine text holds, are removed
// too. Every table is the engine's, from api/text-rule.json, so both sides
// read one Unicode version. Both run the `invisible` cases of
// api/plugin-ui-cases.json.

import tables from "../../../../api/text-rule.json";

type Ranges = readonly (readonly number[])[];

const FIRST_SURROGATE = 0xd800;
const LAST_SURROGATE = 0xdfff;
const ZWNJ = 0x200c;
const ZWJ = 0x200d;
const BLACK_FLAG = 0x1f3f4;
/** VARIATION SELECTOR-16, which may follow the flag in a tag base. */
const EMOJI_PRESENTATION = 0xfe0f;
const CANCEL_TAG = 0xe007f;
const FIRST_TAG = 0xe0020;
const LAST_TAG = 0xe007e;
const TAG_OFFSET = 0xe0000;
/** The most tags a subdivision id spells: three digits and four more. */
const MAX_FLAG_TAGS = 7;
const SUBDIVISION_ID = /^(?:[a-z]{2}|[0-9]{3})[a-z0-9]{1,4}$/;

/** Whether `code` is in one of `ranges`, which are sorted and apart. */
function isIn(ranges: Ranges, code: number): boolean {
  let low = 0;
  let high = ranges.length - 1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    const [first = 0, last = 0] = ranges[middle] ?? [];
    if (code < first) {
      high = middle - 1;
    } else if (code > last) {
      low = middle + 1;
    } else {
      return true;
    }
  }
  return false;
}

const codeOf = (point: string | undefined): number => point?.codePointAt(0) ?? -1;
const isTag = (code: number) => code >= FIRST_TAG && code <= LAST_TAG;
const isTransparent = (code: number) => isIn(tables.transparent, code);
const isExtend = (code: number) => isIn(tables.extend, code);
const isPictographic = (code: number) => isIn(tables.extendedPictographic, code);
const canJoinNext = (code: number) => isIn(tables.leftJoining, code) || isIn(tables.dualJoining, code);
const canJoinPrevious = (code: number) => isIn(tables.rightJoining, code) || isIn(tables.dualJoining, code);

const isSurrogate = (code: number) => code >= FIRST_SURROGATE && code <= LAST_SURROGATE;

/** Whether `character` is of a category the rule removes outside the contexts where it joins. */
export function isInvisible(character: string): boolean {
  const code = codeOf(character);
  return isIn(tables.invisible, code) || isSurrogate(code);
}

/** The code of the nearest point before `index` that `skip` does not pass over; -1 when none. */
function before(points: readonly string[], index: number, skip: (code: number) => boolean): number {
  for (let at = index - 1; at >= 0; at -= 1) {
    const code = codeOf(points[at]);
    if (!skip(code)) {
      return code;
    }
  }
  return -1;
}

function after(points: readonly string[], index: number, skip: (code: number) => boolean): number {
  for (let at = index + 1; at < points.length; at += 1) {
    const code = codeOf(points[at]);
    if (!skip(code)) {
      return code;
    }
  }
  return -1;
}

const followsVirama = (points: readonly string[], index: number) => isIn(tables.virama, codeOf(points[index - 1]));

/** RFC 5892 A.1: `(L|D) T* ZWNJ T* (R|D)` by Joining_Type. */
const joinsLetters = (points: readonly string[], index: number) =>
  canJoinNext(before(points, index, isTransparent)) && canJoinPrevious(after(points, index, isTransparent));

/** UAX #29 GB11: `\p{Extended_Pictographic} Extend* ZWJ × \p{Extended_Pictographic}`. */
const joinsPictographs = (points: readonly string[], index: number) =>
  isPictographic(before(points, index, isExtend)) && isPictographic(codeOf(points[index + 1]));

/** Whether the points before `start` end in a tag base: U+1F3F4, alone or followed by U+FE0F. */
function isTagBase(points: readonly string[], start: number): boolean {
  const last = codeOf(points[start - 1]);
  return last === BLACK_FLAG || (last === EMOJI_PRESENTATION && codeOf(points[start - 2]) === BLACK_FLAG);
}

/** Whether the tag at `index` belongs to a flag tag sequence whose tags spell a subdivision id. */
function isFlagTag(points: readonly string[], index: number): boolean {
  let start = index;
  while (start > 0 && index - start <= MAX_FLAG_TAGS && isTag(codeOf(points[start - 1]))) {
    start -= 1;
  }
  if (!isTagBase(points, start)) {
    return false;
  }
  let spec = "";
  for (let at = start; isTag(codeOf(points[at])) && spec.length <= MAX_FLAG_TAGS; at += 1) {
    spec += String.fromCodePoint(codeOf(points[at]) - TAG_OFFSET);
  }
  const end = start + spec.length;
  return codeOf(points[end]) === CANCEL_TAG && index <= end && SUBDIVISION_ID.test(spec);
}

/** Whether the code point at `index` of `points` stays: it is not invisible, or it joins where it is. */
export function isKept(points: readonly string[], index: number): boolean {
  const point = points[index] ?? "";
  if (!isInvisible(point)) {
    return true;
  }
  const code = codeOf(point);
  if (code === ZWNJ) {
    return followsVirama(points, index) || joinsLetters(points, index);
  }
  if (code === ZWJ) {
    return followsVirama(points, index) || joinsPictographs(points, index);
  }
  return (isTag(code) || code === CANCEL_TAG) && isFlagTag(points, index);
}

/** `text` without the characters the rule removes. */
export function keep(text: string): string {
  const points = [...text];
  return points.filter((_point, index) => isKept(points, index)).join("");
}
