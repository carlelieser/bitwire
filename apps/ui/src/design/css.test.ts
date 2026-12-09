import { describe, expect, it } from "vitest";

import { tokenCss } from "./css";
import { shared, themed } from "./tokens";

function block(css: string, selector: string): string {
  const start = css.indexOf(selector);
  expect(start, `${selector} is missing`).toBeGreaterThanOrEqual(0);
  return css.slice(start, css.indexOf("}", start));
}

describe("tokenCss", () => {
  const css = tokenCss();

  it("declares every themed token for light and for dark", () => {
    const light = block(css, ":root {");
    const dark = block(css, ':root[data-theme="dark"]');
    for (const name of Object.keys(themed)) {
      expect(light).toContain(`--${name}:`);
      expect(dark).toContain(`--${name}:`);
    }
  });

  it("uses the dark values in dark mode", () => {
    expect(block(css, ':root[data-theme="dark"]')).toContain("--surface-1: #151a1b;");
    expect(block(css, ":root {")).toContain("--surface-1: #ffffff;");
  });

  it("resolves aliases to tokens that exist", () => {
    for (const values of Object.values(themed)) {
      for (const value of Object.values(values)) {
        if (typeof value !== "string") {
          expect(Object.keys(themed)).toContain(value.alias);
        }
      }
    }
    expect(css).toContain("--focus-ring: var(--accent);");
  });

  it("declares shared tokens and type styles once, at the root", () => {
    for (const name of Object.keys(shared)) {
      expect(css.split(`--${name}:`).length - 1, name).toBe(1);
    }
    expect(css).toContain("--type-body-size: 13px;");
  });

  it("lets data-theme override the system setting", () => {
    expect(css).toContain(':root:not([data-theme="light"])');
  });
});
