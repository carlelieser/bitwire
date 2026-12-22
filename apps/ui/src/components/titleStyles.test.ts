import { describe, expect, it } from "vitest";

import choices from "./choices.css?raw";
import components from "./components.css?raw";

/** The declarations of the first rule of `css` whose selector is exactly `selector`. */
function rule(css: string, selector: string): string {
  const start = css.indexOf(`\n${selector} {`);
  return start < 0 ? "" : css.slice(start, css.indexOf("}", start));
}

describe("a title with a long name in it", () => {
  it("wraps an unbroken name inside a sheet's title and a confirmation's, not out of the dialog", () => {
    expect(rule(components, ".bw-sheet-title")).toMatch(/overflow-wrap: anywhere;/);
    expect(rule(choices, ".bw-confirm-title")).toMatch(/overflow-wrap: anywhere;/);
  });
});
