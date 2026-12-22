import { describe, expect, it } from "vitest";

const STYLESHEETS = import.meta.glob<string>("../**/*.css", { query: "?raw", import: "default", eager: true });
const OWN = "./request.css";

function classesOf(css: string): Set<string> {
  return new Set([...css.matchAll(/\.(request-[a-z0-9-]*)/g)].map((match) => match[1] ?? ""));
}

describe("the Request tab's stylesheet", () => {
  it("defines no class another stylesheet defines", () => {
    const own = classesOf(STYLESHEETS[OWN] ?? "");
    const others = Object.entries(STYLESHEETS).filter(([file]) => file !== OWN);
    const shared = [...own].flatMap((name) => others.filter(([, css]) => classesOf(css).has(name)).map(([file]) => `${name} in ${file}`));

    expect(own.size).toBeGreaterThan(0);
    expect(shared).toEqual([]);
  });

  it("lets a long header name wrap in a column of its own instead of squeezing the value", () => {
    const css = STYLESHEETS[OWN] ?? "";
    const columns = /\.detail-list\.request-response \{[^}]*grid-template-columns: minmax\(0, 11rem\) minmax\(0, 1fr\)/;
    const name = /\.request-response dt \{[^}]*min-width: 0;[^}]*overflow-wrap: anywhere/;
    const value = /\.request-response dd \{[^}]*min-width: 0/;

    expect(css).toMatch(columns);
    expect(css).toMatch(name);
    expect(css).toMatch(value);
  });
});
