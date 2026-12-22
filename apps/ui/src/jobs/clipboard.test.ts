import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { urlCopy } from "./clipboard";
import type { Row } from "./table";

const row = (input: string): Row => ({ job: { input } as JobView, speed: 0, connections: 0, revision: 0 });

describe("urlCopy", () => {
  it("copies one URL as it is", () => {
    expect(urlCopy([row("https://example.com/a.zip")])).toEqual({ text: "https://example.com/a.zip", what: "URL" });
  });

  it("copies several URLs one per line and counts them", () => {
    expect(urlCopy([row("https://a.test/1"), row("https://b.test/2"), row("https://c.test/3")])).toEqual({
      text: "https://a.test/1\nhttps://b.test/2\nhttps://c.test/3",
      what: "3 URLs",
    });
  });
});
