import { describe, expect, it } from "vitest";

import css from "./joblist.css?raw";

function rule(selector: string): string {
  const start = css.indexOf(`\n${selector} {`);
  return start < 0 ? "" : css.slice(start, css.indexOf("}", start));
}

describe("the State column as the list narrows", () => {
  it("never cuts the state's word", () => {
    expect(rule(".cell.state .state-word")).toMatch(/flex: none;/);
  });

  it("cuts the detail at its end, and moves it out of sight once too little of it would show", () => {
    expect(rule(".cell.state .state-detail")).toMatch(/flex: 1 1 4em;[\s\S]*overflow: hidden;[\s\S]*text-overflow: ellipsis;/);
    expect(rule(".cell.state .label")).toMatch(/flex-wrap: wrap;[\s\S]*height: var\(--type-body-line\);[\s\S]*overflow: hidden;/);
  });

  it("never hides the progress bar for want of room", () => {
    expect(css).not.toMatch(/\.bw-progress\s*\{\s*display: none;/);
  });
});
