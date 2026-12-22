import { describe, expect, it } from "vitest";

import type { RequestView } from "../engine/rpc.gen";
import { requestRows, requestText } from "./requestModel";

const LINK = "https://example.com/a.iso";
const SAVED: RequestView = {
  headerNames: ["Authorization", "X-Api-Key"],
  cookies: { count: 3, names: ["session", "theme"] },
  userAgent: "Mozilla/5.0",
  referrerOrigin: "https://example.com",
};

const rowsOf = (view: RequestView, maxConnections?: number) => requestRows({ input: LINK, ...(maxConnections === undefined ? {} : { maxConnections }) }, view);

describe("requestRows", () => {
  it("lists what is saved, worded as the editor words it", () => {
    expect(rowsOf(SAVED, 6).map((row) => [row.label, row.text, row.note])).toEqual([
      ["Link", LINK, undefined],
      ["User agent", "Mozilla/5.0", undefined],
      ["Referrer", "https://example.com", "Only its site is shown."],
      ["Headers", "2 headers saved: Authorization, X-Api-Key. Values are not shown.", undefined],
      ["Cookies", "3 cookies saved: session, theme. Values are not shown.", undefined],
      ["Connections", "6", undefined],
    ]);
  });

  it("says what a job without options sends", () => {
    expect(rowsOf({}).map((row) => [row.label, row.text])).toEqual([
      ["Link", LINK],
      ["User agent", "Bitwire's own"],
      ["Referrer", "None"],
      ["Headers", "None"],
      ["Cookies", "None"],
      ["Connections", "Default"],
    ]);
  });

  it("sets machine strings in the mono face and words in the sans", () => {
    expect(rowsOf(SAVED).map((row) => row.isMonospace)).toEqual([true, true, true, false, false, false]);
    expect(rowsOf({}).map((row) => row.isMonospace)).toEqual([true, false, false, false, false, false]);
  });

  it("shows no method, which the API does not report", () => {
    expect(rowsOf(SAVED).map((row) => row.label)).not.toContain("Method");
    expect(rowsOf(SAVED).some((row) => /^(GET|POST|HEAD)$/.test(row.text))).toBe(false);
  });

  it("words one header or cookie in the singular", () => {
    const [, , , headers, cookies] = rowsOf({ headerNames: ["X-Token"], cookies: { count: 1, names: ["session"] } });

    expect(headers?.text).toBe("1 header saved: X-Token. Its value is not shown.");
    expect(cookies?.text).toBe("1 cookie saved: session. Its value is not shown.");
  });
});

describe("a link with a user name and password", () => {
  const SIGNED_IN = "https://alice:s3cret@example.com/a.iso?x=1";
  const rows = requestRows({ input: SIGNED_IN }, {});

  it("is shown without them", () => {
    expect(rows[0]?.text).toBe("https://example.com/a.iso?x=1");
  });

  it("is shown without either alone", () => {
    expect(requestRows({ input: "https://alice@example.com/a.iso" }, {})[0]?.text).toBe("https://example.com/a.iso");
    expect(requestRows({ input: "https://:s3cret@example.com/a.iso" }, {})[0]?.text).toBe("https://example.com/a.iso");
  });

  it("is copied without them", () => {
    expect(requestText(rows)).not.toMatch(/alice|s3cret/);
    expect(requestText(rows)).toContain("Link: https://example.com/a.iso?x=1");
  });

  it("is left as it is when it has none, whatever it points at", () => {
    for (const link of [LINK, "magnet:?xt=urn:btih:abc&dn=a", "/Users/me/a.torrent", "https://example.com/a@b"]) {
      expect(requestRows({ input: link }, {})[0]?.text).toBe(link);
    }
  });
});

describe("requestText", () => {
  it("is a line a row, label and text", () => {
    expect(requestText(rowsOf({ headerNames: ["X-Token"] }))).toBe(
      [`Link: ${LINK}`, "User agent: Bitwire's own", "Referrer: None", "Headers: 1 header saved: X-Token. Its value is not shown.", "Cookies: None", "Connections: Default"].join("\n"),
    );
  });
});
