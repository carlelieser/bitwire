import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { shownProgress, verifiedPercent } from "./progress";

const row = (job: Partial<JobView>, verifiedBytes?: number) => ({ job: { state: "verifying", completedBytes: 200, totalBytes: 200, ...job } as JobView, ...(verifiedBytes === undefined ? {} : { verifiedBytes }) });

describe("shownProgress", () => {
  it("reads Verifying with the share hashed, and the bar tracks it", () => {
    expect(shownProgress(row({}, 126), 1000)).toEqual({ value: 63, label: "Verifying 63%" });
  });

  it("rounds down, so 100% means every byte was hashed", () => {
    expect(shownProgress(row({}, 199), 1000)).toEqual({ value: 99, label: "Verifying 99%" });
    expect(shownProgress(row({}, 200), 1000)).toEqual({ value: 100, label: "Verifying 100%" });
  });

  it("reads plain Verifying with an indeterminate bar until the engine reports bytes hashed", () => {
    expect(shownProgress(row({}), 1000)).toEqual({ value: undefined, label: "Verifying" });
    expect(verifiedPercent(row({ completedBytes: 0 }, 0))).toBeUndefined();
  });

  it("shows the download's percent or bytes in any other state", () => {
    expect(shownProgress(row({ state: "active", completedBytes: 50 }, 10), 1000)).toEqual({ value: 25, label: "25%" });
    expect(shownProgress(row({ state: "active", completedBytes: 1500, totalBytes: undefined }), 1000)).toEqual({ value: undefined, label: "1.5 KB" });
  });
});
