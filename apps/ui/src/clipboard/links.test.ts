import { describe, expect, it } from "vitest";

import { copiedLinks } from "./links";

const LISTED = ["iso", "zip", "7z"];

describe("copied links", () => {
  it("is a link to a file of a listed extension, with its name and host", () => {
    expect(copiedLinks("https://mirror.example:8080/pub/ubuntu%2024.iso", LISTED)).toEqual([
      { url: "https://mirror.example:8080/pub/ubuntu%2024.iso", filename: "ubuntu 24.iso", host: "mirror.example:8080" },
    ]);
  });

  it("ignores case, in the link and in the list", () => {
    expect(copiedLinks("HTTPS://X.EXAMPLE/File.ISO", ["Iso"])).toHaveLength(1);
  });

  it("is nothing for an extension that is not listed, or none", () => {
    expect(copiedLinks("https://x.example/page.html", LISTED)).toEqual([]);
    expect(copiedLinks("https://x.example/download", LISTED)).toEqual([]);
    expect(copiedLinks("https://x.example/file.iso", [])).toEqual([]);
    expect(copiedLinks("https://x.example/", LISTED)).toEqual([]);
  });

  it("looks at the path, never the query or the fragment", () => {
    expect(copiedLinks("https://x.example/get?file=a.iso", LISTED)).toEqual([]);
    expect(copiedLinks("https://x.example/a.iso?token=1#top", LISTED)).toHaveLength(1);
  });

  it("takes the schemes of the downloads Bitwire makes, and no others", () => {
    expect(copiedLinks("ftp://x.example/a.zip", LISTED)).toHaveLength(1);
    expect(copiedLinks("sftp://x.example/a.zip", LISTED)).toHaveLength(1);
    expect(copiedLinks("file:///tmp/a.zip", LISTED)).toEqual([]);
    expect(copiedLinks("javascript:alert(1)//a.zip", LISTED)).toEqual([]);
    expect(copiedLinks("/Users/me/a.zip", LISTED)).toEqual([]);
  });

  it("is several links when each line is one, each once", () => {
    const found = copiedLinks("https://a.example/1.iso\r\n\r\nhttps://b.example/2.zip\nhttps://a.example/1.iso\n", LISTED);

    expect(found.map((link) => link.filename)).toEqual(["1.iso", "2.zip"]);
  });

  it("is nothing when any line is something else", () => {
    expect(copiedLinks("get https://a.example/1.iso now", LISTED)).toEqual([]);
    expect(copiedLinks("https://a.example/1.iso\nhttps://a.example/page.html", LISTED)).toEqual([]);
    expect(copiedLinks("https://a.example/1.iso\nnotes", LISTED)).toEqual([]);
    expect(copiedLinks("  \n ", LISTED)).toEqual([]);
  });

  it("is nothing for a text too long to be a few links", () => {
    const many = Array.from({ length: 101 }, (_, index) => `https://a.example/${index}.iso`).join("\n");

    expect(copiedLinks(many, LISTED)).toEqual([]);
    expect(copiedLinks(`https://a.example/${"a".repeat(70_000)}.iso`, LISTED)).toEqual([]);
  });

  it("keeps a name whose escapes are broken as it is", () => {
    expect(copiedLinks("https://a.example/100%.iso", LISTED)[0]?.filename).toBe("100%.iso");
  });
});
