import { describe, expect, it } from "vitest";

import { formatRate } from "./rate";
import labels from "./rateLabels.json";

describe("rate labels shared with the tray", () => {
  it.each(labels.cases as [number, string][])("writes %i bytes per second as %j", (bytes, text) => {
    expect(formatRate(bytes)).toBe(text);
  });
});
