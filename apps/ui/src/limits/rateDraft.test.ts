import { describe, expect, it } from "vitest";

import { checkRate, rateDraftOf, rateSetting, settingRate, settled, withSwitch } from "./rateDraft";

describe("rateDraftOf", () => {
  it("is off with no limit", () => {
    expect(rateDraftOf(null)).toEqual({ isOn: false, amount: "", unit: "MB" });
    expect(rateDraftOf(undefined)).toEqual({ isOn: false, amount: "", unit: "MB" });
  });

  it("holds a limit in MB/s from 1 MB/s when it is whole KB/s, in KB/s otherwise", () => {
    expect(rateDraftOf(5_000_000)).toEqual({ isOn: true, amount: "5", unit: "MB" });
    expect(rateDraftOf(1_500_000)).toEqual({ isOn: true, amount: "1.5", unit: "MB" });
    expect(rateDraftOf(2_345_000)).toEqual({ isOn: true, amount: "2.345", unit: "MB" });
    expect(rateDraftOf(500_000)).toEqual({ isOn: true, amount: "500", unit: "KB" });
    expect(rateDraftOf(1_234_567)).toEqual({ isOn: true, amount: "1234.567", unit: "KB" });
    expect(rateDraftOf(1_000)).toEqual({ isOn: true, amount: "1", unit: "KB" });
    expect(rateDraftOf(100_000_000_000)).toEqual({ isOn: true, amount: "100000", unit: "MB" });
  });

  it("reads back as the same bytes", () => {
    for (const bytes of [1_000, 999_999, 1_234_567, 1_500_000, 5_000_000, 100_000_000_000]) {
      expect(checkRate(rateDraftOf(bytes))).toEqual({ value: bytes });
    }
  });
});

describe("checkRate", () => {
  const on = (amount: string, unit: "KB" | "MB" = "MB") => ({ isOn: true, amount, unit });

  it("is no limit while the switch is off, whatever the number says", () => {
    expect(checkRate({ isOn: false, amount: "nonsense", unit: "MB" })).toEqual({ value: null });
  });

  it("turns the number and unit into bytes per second", () => {
    expect(checkRate(on("5"))).toEqual({ value: 5_000_000 });
    expect(checkRate(on(" 1.5 "))).toEqual({ value: 1_500_000 });
    expect(checkRate(on("500", "KB"))).toEqual({ value: 500_000 });
    expect(checkRate(on(".5"))).toEqual({ value: 500_000 });
  });

  it("takes a unit typed with the number in place of the one beside it, as the palette does", () => {
    expect(checkRate(on("500k"))).toEqual({ value: 500_000 });
    expect(checkRate(on("1.5M", "KB"))).toEqual({ value: 1_500_000 });
    expect(checkRate(on(" 5 MB/s ", "KB"))).toEqual({ value: 5_000_000 });
    expect(checkRate(on("2g"))).toEqual({ value: 2_000_000_000 });
    expect(checkRate(on("500GB"))).toEqual({ problem: "Enter a speed from 1 KB/s to 100 GB/s." });
  });

  it("accepts the ends of the range and refuses past them", () => {
    expect(checkRate(on("1", "KB"))).toEqual({ value: 1_000 });
    expect(checkRate(on("100000"))).toEqual({ value: 100_000_000_000 });
    for (const [amount, unit] of [["0.9", "KB"], ["0", "MB"], ["100001", "MB"]] as const) {
      expect(checkRate(on(amount, unit))).toEqual({ problem: "Enter a speed from 1 KB/s to 100 GB/s." });
    }
  });

  it("refuses text that is not a number", () => {
    for (const amount of ["", "  ", "five", "-1", "1e3", "1,5", "1.", "off", "5 bananas"]) {
      expect(checkRate(on(amount))).toEqual({ problem: "Enter a speed such as 5 or 500k." });
    }
  });
});

describe("settled", () => {
  const on = (amount: string, unit: "KB" | "MB" = "MB") => ({ isOn: true, amount, unit });

  it("writes a number with its own unit as the number and unit the field shows", () => {
    expect(settled(on("500k"))).toEqual({ isOn: true, amount: "500", unit: "KB" });
    expect(settled(on("1.5M", "KB"))).toEqual({ isOn: true, amount: "1.5", unit: "MB" });
  });

  it("leaves a plain number, a switch that is off, and a text that is not a limit as they are", () => {
    for (const draft of [on("5", "KB"), { isOn: false, amount: "500k", unit: "MB" as const }, on("fast"), on("500GB")]) {
      expect(settled(draft)).toEqual(draft);
    }
  });
});

describe("withSwitch", () => {
  it("starts a blank field at 1", () => {
    expect(withSwitch({ isOn: false, amount: "", unit: "MB" }, true)).toEqual({ isOn: true, amount: "1", unit: "MB" });
  });

  it("keeps the number when switched on and off", () => {
    const off = withSwitch({ isOn: true, amount: "7", unit: "KB" }, false);
    expect(off).toEqual({ isOn: false, amount: "7", unit: "KB" });
    expect(withSwitch(off, true)).toEqual({ isOn: true, amount: "7", unit: "KB" });
  });
});

describe("the engine's text", () => {
  it("writes a limit in the largest decimal unit that holds it exactly", () => {
    expect(rateSetting(5_000_000)).toBe("5MB");
    expect(rateSetting(1_500_000)).toBe("1500KB");
    expect(rateSetting(2_000_000_000)).toBe("2GB");
    expect(rateSetting(1_234_567)).toBe("1234567B");
  });

  it("reads what the engine wrote, and no limit when it wrote none", () => {
    expect(settingRate("5MB")).toBe(5_000_000);
    expect(settingRate("512KiB")).toBe(524_288);
    expect(settingRate("1234567B")).toBe(1_234_567);
    expect(settingRate(undefined)).toBeNull();
    expect(settingRate("unlimited")).toBeNull();
  });
});
