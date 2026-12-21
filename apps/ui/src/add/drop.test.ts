import { describe, expect, it } from "vitest";

import { type DroppedFile, isAddable, readDrop, unreadableMessage } from "./drop";
import { parseInputs } from "./model";

function file(name: string, content: string, type = "", size = content.length): DroppedFile {
  return { name, type, size, text: () => Promise.resolve(content) };
}

const LIST = Array.from({ length: 10 }, (_, index) => `https://a.example/file-${index}.zip`).join("\n");

describe("readDrop", () => {
  it("turns a link and a ten-line list into eleven entries", async () => {
    const dropped = await readDrop({ files: [file("links.txt", LIST, "text/plain")], uriList: "https://a.example/big.iso", text: "" });

    expect(parseInputs(dropped.text).inputs).toHaveLength(11);
    expect(dropped.unreadable).toEqual([]);
  });

  it("reads a link dragged from a browser once, though it arrives as address and as text", async () => {
    const dropped = await readDrop({ files: [], uriList: "# a comment\nhttps://a.example/big.iso\n", text: "https://a.example/big.iso" });

    expect(parseInputs(dropped.text)).toEqual({ inputs: ["https://a.example/big.iso"], rejected: [] });
  });

  it("reads a list by its name when the system gives it no type", async () => {
    const dropped = await readDrop({ files: [file("urls.TXT", "https://a.example/one")], uriList: "", text: "" });

    expect(dropped.text).toBe("https://a.example/one");
  });

  it("names the files that are not lists, and a list too big to be one", async () => {
    const dropped = await readDrop({
      files: [file("a.torrent", "d8:announce", "application/x-bittorrent"), file("huge.txt", "x", "text/plain", 2 * 1024 * 1024)],
      uriList: "",
      text: "",
    });

    expect(dropped.text).toBe("");
    expect(dropped.unreadable).toEqual(["a.torrent", "huge.txt"]);
  });
});

describe("what a drag carries", () => {
  it("is addable when it holds files, addresses, or text", () => {
    expect(isAddable(["Files"])).toBe(true);
    expect(isAddable(["text/uri-list", "text/html"])).toBe(true);
    expect(isAddable(["text/html"])).toBe(false);
  });

  it("explains the files that can't be added", () => {
    expect(unreadableMessage([])).toBeUndefined();
    expect(unreadableMessage(["a.torrent"])).toBe("Bitwire can't add a.torrent. Drop links, or a text file of links.");
    expect(unreadableMessage(["a.torrent", "b.iso"])).toBe("Bitwire can't add 2 files. Drop links, or a text file of links.");
  });
});
