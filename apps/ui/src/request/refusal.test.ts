import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { placeOf, refusalAt, rowOfSent, withoutRefusal } from "./refusal";

const refused = (data: object) => new EngineError({ code: 1104, message: "the engine's own words", data: { kind: "invalid_input", ...data } });

describe("placeOf", () => {
  it("reads the entry, the header, and the part from the path", () => {
    expect(placeOf(refused({ field: "headers", path: "inputs[1].options.headers[2].value" }))).toEqual({ field: "headers", scope: "entry", entry: 1, header: { index: 2, part: "value" } });
  });

  it("tells options shared by the call from an option of the one job a call is about", () => {
    expect(placeOf(refused({ field: "cookies", path: "options.cookies" }))).toMatchObject({ scope: "shared" });
    expect(placeOf(refused({ field: "headers", path: "headers[0].name" }))).toEqual({ field: "headers", scope: "own", header: { index: 0, part: "name" } });
  });

  it("keeps the field when the path is one it does not know", () => {
    expect(placeOf(refused({ field: "userAgent", path: "something.else" }))).toEqual({ field: "userAgent", scope: "own" });
  });

  it("reads a job's speed limit from each of the three paths, worded from its rule", () => {
    const rule = { name: "outOfRange", min: 1_000, max: 100_000_000_000 };
    const text = "Enter a speed from 1 KB/s to 100 GB/s.";

    expect(placeOf(refused({ field: "downloadLimit", rule, path: "inputs[2].options.downloadLimit" }))).toEqual({ field: "downloadLimit", scope: "entry", entry: 2, limitText: text });
    expect(placeOf(refused({ field: "downloadLimit", rule, path: "options.downloadLimit" }))).toMatchObject({ scope: "shared", limitText: text });
    expect(placeOf(refused({ field: "downloadLimit", rule, path: "downloadLimit" }))).toEqual({ field: "downloadLimit", scope: "own", limitText: text });
  });

  it("words a speed limit's rule it does not know as the engine's message", () => {
    expect(placeOf(refused({ field: "downloadLimit", rule: { name: "other" }, path: "downloadLimit" }))).toMatchObject({ limitText: "the engine's own words." });
  });

  it("is nothing for a refusal that names no option, or an engine-wide speed limit", () => {
    expect(placeOf(refused({}))).toBeUndefined();
    expect(placeOf(refused({ field: "limits.download" }))).toBeUndefined();
    expect(placeOf(new Error("boom"))).toBeUndefined();
  });
});

describe("rowOfSent", () => {
  it("counts only the rows that are sent", () => {
    const rows = [{ name: "", value: "" }, { name: "A", value: "" }, { name: " ", value: " " }, { name: "", value: "v" }];

    expect(rowOfSent(rows, 0)).toBe(1);
    expect(rowOfSent(rows, 1)).toBe(3);
    expect(rowOfSent(rows, 2)).toBeUndefined();
  });
});

describe("refusalAt", () => {
  it("words a refused header name, value, and row by their number in the list shown", () => {
    const rows = [{ name: "", value: "" }, { name: "Host", value: "x" }];

    expect(refusalAt({ field: "headers", scope: "own", header: { index: 0, part: "name" } }, rows).headers).toMatchObject({ header: { row: 1, part: "name" }, text: expect.stringContaining("Header 2's name") });
    expect(refusalAt({ field: "headers", scope: "own", header: { index: 0, part: "value" } }, rows).headers?.text).toBe("Header 2's value can't be used: it must be printable ASCII, at most 8 KiB.");
    expect(refusalAt({ field: "headers", scope: "own", header: { index: 0 } }, rows).headers?.text).toBe("Header 2 can't be used.");
  });

  it("words an option as a whole when no header is named, and shared ones as reaching several sites", () => {
    expect(refusalAt({ field: "maxConnections", scope: "own" }).maxConnections?.text).toBe("Enter a whole number from 1 to 32.");
    expect(refusalAt({ field: "cookies", scope: "shared" }).cookies?.text).toContain("would reach more than one site");
  });

  it("shows a refused speed limit in the wording of the queue's, with the bounds as rates", () => {
    const place = placeOf(refused({ field: "downloadLimit", rule: { name: "notARate" }, path: "downloadLimit" }));

    expect(refusalAt(place as never).downloadLimit?.text).toBe("Enter a speed such as 5 or 500k.");
  });

  it("drops a refusal once its field is edited and keeps the others", () => {
    expect(withoutRefusal({ headers: { text: "a" }, cookies: { text: "b" } }, "headers")).toEqual({ cookies: { text: "b" } });
  });
});
