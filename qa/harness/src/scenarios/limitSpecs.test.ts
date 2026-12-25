import { expect, test } from "vitest";
import { bytesOfSetting } from "./limitSpecs.ts";

test("a limit the engine gives as text is read as decimal bytes per second", () => {
  expect(bytesOfSetting("5MB")).toBe(5_000_000);
  expect(bytesOfSetting("1.5 MB/s")).toBe(1_500_000);
  expect(bytesOfSetting("750KB")).toBe(750_000);
});

test("a number is taken as bytes per second, and none as null", () => {
  expect(bytesOfSetting(2_000_000)).toBe(2_000_000);
  expect(bytesOfSetting(null)).toBeNull();
  expect(bytesOfSetting("unlimited")).toBeNull();
});

test("text that is not a rate is not read as one", () => {
  expect(bytesOfSetting("fast")).toBeUndefined();
});
