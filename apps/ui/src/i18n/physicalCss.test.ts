import { describe, expect, it } from "vitest";

import { type Allowlist, checkAllowlist } from "./allowlist";
import ALLOWED from "./physicalCss.allowlist.json";
import { findPhysical } from "./physicalCss";

const STYLESHEETS = import.meta.glob<string>("../**/*.css", { query: "?raw", import: "default", eager: true });

const stylesheets = Object.fromEntries(Object.entries(STYLESHEETS).map(([path, text]) => [path.replace(/^\.\.\//, "src/"), text]));

const LIST: Allowlist = { name: "src/i18n/physicalCss.allowlist.json", counted: "physical left or right declarations", counts: ALLOWED };

const PHYSICAL = [
  "margin-left: 4px",
  "margin-right: 4px",
  "padding-left: 2px",
  "padding-right: 2px",
  "border-left: 1px solid",
  "border-right-color: red",
  "border-top-left-radius: 3px",
  "border-bottom-right-radius: 3px",
  "left: 0",
  "right: 0",
  "inset-left: 0",
  "float: left",
  "clear: right",
  "text-align: left",
  "text-align: RIGHT",
  "padding: 0 var(--space-1) 0 var(--space-2)",
  "margin: 1px 2px 3px 4px",
  "inset: 0 0 0 auto",
  "padding: 0 calc(1px + 2px) 0 0",
  "transform: translateX(12px)",
  "transform: scale(2) translateX(-100%)",
];

/** Physical, but not seen yet (`apps/ui/README.md`, *What the checks see*): recorded so a wider check moves them to PHYSICAL. */
const NOT_SEEN_YET = ["border-width: 1px 2px 3px 4px", "border-radius: 1px 2px 3px 4px", "transform: translate(4px, 0)", "transform: translate3d(4px, 0, 0)", "translate: 4px 0"];

const LOGICAL = [
  "margin-inline-start: 4px",
  "padding-inline-end: 2px",
  "border-inline-start: 1px solid",
  "border-start-end-radius: 3px",
  "inset-inline-start: 0",
  "inset: 0",
  "top: 0",
  "float: inline-start",
  "text-align: start",
  "text-align: center",
  "--sidebar-left: 12px",
  'content: "left"',
  "transition: left 1s",
  "margin: 0 auto",
  "padding: 1px 2px 3px 2px",
  "inset: 0 auto 0 auto",
  "padding: 0 calc(1px + 2px) 0 calc(1px + 2px)",
  "transform: translateX(0)",
  "transform: translateX(-0px) translateY(4px)",
  "transform: rotate(90deg)",
];

describe("physical left and right in a stylesheet", () => {
  it.each(PHYSICAL)("are found in %s", (declaration) => {
    expect(findPhysical(`.a {\n  ${declaration};\n}\n`, "a.css")).toEqual([{ line: 2, declaration }]);
  });

  it.each(NOT_SEEN_YET)("do not see yet %s", (declaration) => {
    expect(findPhysical(`.a { ${declaration}; }`, "a.css")).toEqual([]);
  });

  it.each(LOGICAL)("leave alone %s", (declaration) => {
    expect(findPhysical(`.left-pane { ${declaration}; }`, "a.css")).toEqual([]);
  });

  it("may only fall: a count above what is found fails, and a new one fails with its line", () => {
    const list = { ...LIST, counts: { "src/a.css": 2 } };

    expect(checkAllowlist({ "src/a.css": [3] }, list)).toEqual(["src/a.css: 2 allowed in src/i18n/physicalCss.allowlist.json but 1 found; lower its count to 1"]);
    expect(checkAllowlist({ "src/a.css": [3, 5], "src/b.css": [7] }, list)).toEqual(["src/b.css: 1 physical left or right declarations (lines 7), 0 allowed in src/i18n/physicalCss.allowlist.json"]);
  });

  it("stay within the allowlist in every stylesheet", () => {
    expect(Object.keys(stylesheets)).toContain("src/app.css");
    const found = Object.fromEntries(Object.entries(stylesheets).map(([file, css]) => [file, findPhysical(css, file).map((rule) => rule.line)]));

    expect(checkAllowlist(found, LIST)).toEqual([]);
  });
});
