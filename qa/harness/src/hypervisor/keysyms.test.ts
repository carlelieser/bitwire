import { expect, test } from "vitest";
import { chordFor } from "./keyboard.ts";
import { keysymFor } from "./keysyms.ts";

test("letters and digits are their ASCII codes", () => {
  expect(keysymFor("a")).toBe(0x61);
  expect(keysymFor("9")).toBe(0x39);
});

test("named keys and function keys have their X11 keysyms", () => {
  expect(keysymFor("ret")).toBe(0xff0d);
  expect(keysymFor("meta")).toBe(0xffeb);
  expect(keysymFor("f4")).toBe(0xffc1);
  expect(keysymFor("f12")).toBe(0xffc9);
});

test("every key a typed character needs has a keysym", () => {
  const typed = "abcXYZ019 -=[];'`\\,./\n\t!@#$%^&*()_+{}:\"~|<>?";
  for (const character of typed) for (const key of chordFor(character)) expect(keysymFor(key)).toBeGreaterThan(0);
});

test("an unknown key is refused by name", () => {
  expect(() => keysymFor("hyper")).toThrow('no keysym for key "hyper"');
});
