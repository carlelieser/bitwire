import { afterEach, describe, expect, it } from "vitest";

import { availableLocales, localeFromAddress, message, startLocale } from "./locale";

const SOURCES = import.meta.glob<string>(["../**/*.{ts,tsx}", "!../**/*.test.{ts,tsx}", "!../**/*.fixtures.ts"], { query: "?raw", import: "default", eager: true });

/** Every id `texts` pass to `message` as written. */
function idsIn(texts: readonly string[]): string[] {
  const ids = texts.flatMap((text) => [...text.matchAll(/\bmessage\(\s*"([^"]+)"/g)].map((found) => found[1] ?? ""));
  return [...new Set(ids)].sort();
}

function root(): HTMLElement {
  return { lang: "", dir: "" } as HTMLElement;
}

afterEach(() => startLocale({ locale: "en-US", region: "en-US" }, root()));

describe("the window's language", () => {
  it("is en-US, with the two test locales generated beside it off a release build", () => {
    expect(availableLocales()).toEqual(["en-US", "en-XA", "ar-XB"]);
  });

  it("is chosen by ?locale= when the build carries it", () => {
    expect(localeFromAddress("?locale=ar-XB&theme=dark")).toBe("ar-XB");
    expect(localeFromAddress("?locale=fr-FR")).toBe("en-US");
    expect(localeFromAddress("")).toBe("en-US");
  });

  it("sets the document's language and direction, and the text of every later message", () => {
    const rightToLeft = root();
    startLocale({ locale: "ar-XB", region: "en-US" }, rightToLeft);

    expect(rightToLeft).toEqual({ lang: "ar-XB", dir: "rtl" });
    expect(message("engine-restart")).toBe("\u200f\u202eRestart engine\u202c\u200f");

    const pseudo = root();
    startLocale({ locale: "en-XA", region: "en-US" }, pseudo);

    expect(pseudo).toEqual({ lang: "en-XA", dir: "ltr" });
    expect(message("engine-restart")).toMatch(/^⟦Ŕéšţåŕţ éñĝîñé ~+.*⟧$/);

    const english = root();
    startLocale({ locale: "en-US", region: "en-US" }, english);

    expect(english).toEqual({ lang: "en", dir: "ltr" });
  });

  it("has every message the code asks for", () => {
    const isMissing = (id: string) => {
      try {
        message(id, {});
        return false;
      } catch (error) {
        return String(error).includes(`no message ${id}`);
      }
    };

    expect(idsIn(['message("engine-restart")', "message( \"no-such-message\", { n })"]).filter(isMissing)).toEqual(["no-such-message"]);
    expect(idsIn(Object.values(SOURCES)).filter(isMissing)).toEqual([]);
  });
});
