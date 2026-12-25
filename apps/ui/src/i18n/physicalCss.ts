// Finds a physical left or right in a stylesheet where a logical property or
// value exists, so the window can mirror in a right-to-left language (P-80
// point 5; A-150 addendum, Q2).

import { parse } from "postcss";

/** A property naming a side or corner: `margin-left`, `border-right-color`, `border-top-left-radius`, `left`. */
const SIDE_PROPERTY = /(^|-)(left|right)(-|$)/;

/** Properties whose `left` or `right` value has a logical one (`inline-start`, `start`). */
const SIDE_VALUED: ReadonlySet<string> = new Set(["float", "clear", "text-align"]);

const SIDE_VALUE = /^(left|right)$/;

/** Shorthands whose four values run top, right, bottom, left. */
const FOUR_SIDED: ReadonlySet<string> = new Set(["margin", "padding", "inset"]);

const HORIZONTAL_SHIFT = /translatex\(([^)]*)\)/g;

const DEPTH_CHANGE: Readonly<Record<string, number>> = { "(": 1, ")": -1 };

const ZERO = /^[-+]?0*\.?0+[a-z%]*$/;

export interface PhysicalDeclaration {
  line: number;
  declaration: string;
}

/** The declarations in `css` that name a physical side. */
export function findPhysical(css: string, file: string): PhysicalDeclaration[] {
  const found: PhysicalDeclaration[] = [];
  parse(css, { from: file }).walkDecls((declaration) => {
    if (isPhysical(declaration.prop.toLowerCase(), declaration.value.trim().toLowerCase())) {
      found.push({ line: declaration.source?.start?.line ?? 0, declaration: `${declaration.prop}: ${declaration.value}` });
    }
  });
  return found;
}

function isPhysical(property: string, value: string): boolean {
  if (property.startsWith("--")) {
    return false;
  }
  const isSideValue = SIDE_VALUED.has(property) && SIDE_VALUE.test(value);
  const isSide = SIDE_PROPERTY.test(property) || isSideValue;
  return isSide || isLopsided(property, value) || shiftsSideways(value);
}

/** A four-value shorthand whose right and left differ. */
function isLopsided(property: string, value: string): boolean {
  const parts = FOUR_SIDED.has(property) ? topLevelParts(value) : [];
  return parts.length === 4 && parts[1] !== parts[3];
}

/** A `translateX` by anything but zero. */
function shiftsSideways(value: string): boolean {
  return [...value.matchAll(HORIZONTAL_SHIFT)].some((shift) => !ZERO.test((shift[1] ?? "").trim()));
}

/** The space-separated parts of a value, keeping `calc(…)` and `var(…)` whole. */
function topLevelParts(value: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let part = "";
  for (const character of value) {
    depth += DEPTH_CHANGE[character] ?? 0;
    if (depth === 0 && /\s/.test(character)) {
      parts.push(part);
      part = "";
    } else {
      part += character;
    }
  }
  return [...parts, part].filter((piece) => piece !== "");
}
