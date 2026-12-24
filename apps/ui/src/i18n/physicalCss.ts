// Finds a physical left or right in a stylesheet where a logical property or
// value exists, so the window can mirror in a right-to-left language (P-80
// point 5; A-150 addendum, Q2).

import { parse } from "postcss";

/** A property naming a side or corner: `margin-left`, `border-right-color`, `border-top-left-radius`, `left`. */
const SIDE_PROPERTY = /(^|-)(left|right)(-|$)/;

/** Properties whose `left` or `right` value has a logical one (`inline-start`, `start`). */
const SIDE_VALUED: ReadonlySet<string> = new Set(["float", "clear", "text-align"]);

const SIDE_VALUE = /^(left|right)$/;

export interface PhysicalDeclaration {
  line: number;
  declaration: string;
}

/** The declarations in `css` that name a physical side. */
export function findPhysical(css: string, file: string): PhysicalDeclaration[] {
  const found: PhysicalDeclaration[] = [];
  parse(css, { from: file }).walkDecls((declaration) => {
    const property = declaration.prop.toLowerCase();
    const isSideValue = SIDE_VALUED.has(property) && SIDE_VALUE.test(declaration.value.trim().toLowerCase());
    const isSideProperty = !property.startsWith("--") && SIDE_PROPERTY.test(property);
    if (isSideProperty || isSideValue) {
      found.push({ line: declaration.source?.start?.line ?? 0, declaration: `${declaration.prop}: ${declaration.value}` });
    }
  });
  return found;
}
