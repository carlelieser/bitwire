import { describe, expect, it } from "vitest";

import { formatNumbersInEnglish } from "../testing/englishNumbers";
import { removalBody, removalTitle } from "./removal";

formatNumbersInEnglish();

describe("the Keep history question's body", () => {
  it("says 1 minute, not 1 minutes, and 1 more for one more", () => {
    expect(removalBody({ now: 2, later: 1, minutes: 1 })).toBe("2 downloads will be removed from history. The files stay. 1 more will be removed once Bitwire has confirmed this computer's clock, after about 1 minute of running.");
  });

  it("says 1 will be removed, with 1 minute, when none go now", () => {
    expect(removalBody({ now: 0, later: 1, minutes: 1 })).toBe("No downloads are removed now. 1 will be removed once Bitwire has confirmed this computer's clock, after about 1 minute of running. The files stay.");
  });

  it("writes counts with the system's thousands separator", () => {
    expect(removalBody({ now: 1200, later: 3400, minutes: 20 })).toBe("1,200 downloads will be removed from history. The files stay. 3,400 more will be removed once Bitwire has confirmed this computer's clock, after about 20 minutes of running.");
  });
});

describe("the Keep history question's title", () => {
  it("writes the number with the system's thousands separator", () => {
    expect(removalTitle("36500d")).toBe("Remove downloads older than 36,500 days from history?");
    expect(removalTitle("1000000 items")).toBe("Remove all but the last 1,000,000 downloads from history?");
  });
});
