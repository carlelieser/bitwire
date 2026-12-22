import { describe, expect, it } from "vitest";

import css from "./choices.css?raw";

/** The declarations of the first rule whose selector is exactly `selector`. */
function rule(selector: string): string {
  const start = css.indexOf(`\n${selector} {`);
  return start < 0 ? "" : css.slice(start, css.indexOf("}", start));
}

describe("a select with a long choice or many choices", () => {
  it("cuts the chosen name short on one line in its trigger, and the same for a name in the list", () => {
    for (const selector of [".bw-select > :first-child", ".bw-select-item > :first-child"]) {
      expect(rule(selector), selector).toMatch(/overflow: hidden;[\s\S]*text-overflow: ellipsis;[\s\S]*white-space: nowrap;/);
    }
  });

  it("keeps its list inside the room the popper leaves, scrolling what does not fit", () => {
    expect(rule(".bw-select-list")).toMatch(/max-height: min\(20rem, var\(--kb-popper-content-available-height/);
    expect(rule(".bw-select-list")).toMatch(/overflow-y: auto;/);
  });
});
