import { describe, expect, it } from "vitest";

import css from "../settings.css?raw";

/** The declarations of the first rule whose selector is exactly `selector`. */
function rule(selector: string): string {
  const start = css.indexOf(`\n${selector} {`);
  return start < 0 ? "" : css.slice(start, css.indexOf("}", start));
}

describe("a category with a long name in the list", () => {
  it("wraps an unbroken name inside its row, as it does the folder under it", () => {
    expect(rule(".category-name")).toMatch(/overflow-wrap: anywhere;/);
    expect(rule(".category-detail")).toMatch(/overflow-wrap: anywhere;/);
  });

  it("keeps Remove as wide as it is while it says Counting…, so the buttons do not move", () => {
    expect(rule('.category-item .bw-button[aria-label^="Remove "]')).toMatch(/min-width: 6rem;/);
  });

  it("wraps the name inside the sheet's hints too, such as the folder one that repeats it", () => {
    expect(rule(".category-form .bw-field-message")).toMatch(/overflow-wrap: anywhere;/);
  });
});
