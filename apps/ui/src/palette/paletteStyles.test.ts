import { describe, expect, it } from "vitest";

import css from "./palette.css?raw";

const rules = (source: string): { selector: string; body: string }[] => [...source.matchAll(/([^{}]+)\{([^}]*)\}/g)].map((match) => ({ selector: (match[1] ?? "").trim(), body: match[2] ?? "" }));

describe("the palette list is flat (DESIGN §2)", () => {
  it("has no rule that casts a shadow or keys on a scroll state", () => {
    const list = rules(css).filter((rule) => rule.selector.includes(".palette-list"));

    expect(list.length).toBeGreaterThan(0);
    expect(list.filter((rule) => /shadow|gradient/.test(rule.body) || /\[data-/.test(rule.selector))).toEqual([]);
  });
});
