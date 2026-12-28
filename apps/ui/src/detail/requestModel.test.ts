import { describe, expect, it } from "vitest";

import type { RequestView } from "../engine/rpc.gen";
import { cut, omittedText, requestRows, requestText, responseLines, withheldText } from "./requestModel";

const LINK = "https://example.com/a.iso";
const SAVED: RequestView = {
  headerNames: ["Authorization", "X-Api-Key"],
  cookies: { count: 3, names: ["session", "theme"] },
  userAgent: "Mozilla/5.0",
  referrerOrigin: "https://example.com",
};

const rowsOf = (view: RequestView, maxConnections?: number, downloadLimit?: number) =>
  requestRows({ input: LINK, ...(maxConnections === undefined ? {} : { maxConnections }), ...(downloadLimit === undefined ? {} : { downloadLimit }) }, view);

describe("requestRows", () => {
  it("lists what is saved, worded as the editor words it", () => {
    expect(rowsOf(SAVED, 6, 5_000_000).map((row) => [row.label, row.text, row.note])).toEqual([
      ["Link", LINK, undefined],
      ["User agent", "Mozilla/5.0", undefined],
      ["Referrer", "https://example.com", "Only its site is shown."],
      ["Headers", "2 headers saved: Authorization, X-Api-Key. Values are not shown.", undefined],
      ["Cookies", "3 cookies saved: session, theme. Values are not shown.", undefined],
      ["Connections", "6", undefined],
      ["Speed limit", "5 MB/s", undefined],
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
      ["Speed limit", "None"],
    ]);
  });

  it("sets machine strings in the mono face and words in the sans", () => {
    expect(rowsOf(SAVED).map((row) => row.isMonospace)).toEqual([true, true, true, false, false, false, false]);
    expect(rowsOf({}).map((row) => row.isMonospace)).toEqual([true, false, false, false, false, false, false]);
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

describe("the speed limit row", () => {
  it("reads as the app writes a speed everywhere it only shows one, in the largest unit that holds it", () => {
    const text = (limit: number) => rowsOf({}, undefined, limit).find((row) => row.label === "Speed limit")?.text;

    expect(text(1_500_000)).toBe("1.5 MB/s");
    expect(text(500_000)).toBe("500 KB/s");
    expect(text(1_234)).toBe("1.2 KB/s");
    expect(text(100_000_000_000)).toBe("100 GB/s");
  });

  it("is copied with the others", () => {
    expect(requestText(rowsOf({}, undefined, 2_000_000))).toContain("Speed limit: 2 MB/s");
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
      [`Link: ${LINK}`, "User agent: Bitwire's own", "Referrer: None", "Headers: 1 header saved: X-Token. Its value is not shown.", "Cookies: None", "Connections: Default", "Speed limit: None"].join("\n"),
    );
  });
});

describe("method and last response", () => {
  it("lists the method the engine reports after the link, and never assumes one", () => {
    expect(rowsOf({ method: "GET" }).map((row) => row.label).slice(0, 3)).toEqual(["Link", "Method", "User agent"]);
    expect(rowsOf({}).some((row) => row.label === "Method")).toBe(false);
  });

  it("lists the headers with a value, marks a cut one, and says how often a name was sent", () => {
    const lines = responseLines({
      status: 206,
      headers: [{ name: "etag", value: '"v1"' }, { name: "set-cookie" }, { name: "vary", value: "Accept", count: 2 }, { name: "content-disposition", value: "attachment", isValueCut: true }],
    });

    expect(lines.map((line) => line.text)).toEqual(['"v1"', "Accept (sent 2 times)", `attachment ${cut()}`]);
  });

  it("sums up every header whose value is not shown in one line, from the typed data", () => {
    const withheld = (names: string[]) => withheldText({ status: 200, headers: [...names.map((name) => ({ name })), { name: "etag", value: "x" }] });

    expect(withheld([])).toBeUndefined();
    expect(withheld(["set-cookie"])).toBe("1 header holds a value that is not shown: set-cookie.");
    expect(withheld(["set-cookie", "location"])).toBe("2 headers hold values that are not shown: set-cookie, location.");
    expect(withheldText({ status: 200, headers: [{ name: "set-cookie", count: 70 }] })).toBe("1 header holds a value that is not shown: set-cookie (sent 70 times).");
  });

  it("counts the headers it was not given", () => {
    expect(omittedText({ status: 200, headers: [] })).toBeUndefined();
    expect(omittedText({ status: 200, headers: [], omittedHeaders: 1 })).toBe("1 more header is not listed.");
    expect(omittedText({ status: 200, headers: [], omittedHeaders: 3 })).toBe("3 more headers are not listed.");
  });
});
