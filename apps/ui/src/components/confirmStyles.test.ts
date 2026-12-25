import { describe, expect, it } from "vitest";

import choices from "./choices.css?raw";

function rule(css: string, selector: string): string {
  const start = css.indexOf(`\n${selector} {`);
  return start < 0 ? "" : css.slice(start, css.indexOf("}", start));
}

describe("a confirmation that cannot be confirmed yet", () => {
  it("shows its destructive button as off, not in the colour of one that can be pressed", () => {
    expect(rule(choices, '.bw-button[data-variant="destructive"]:disabled')).toMatch(/background: var\(--surface-1\);[\s\S]*color: var\(--ink-disabled\);/);
  });
});
