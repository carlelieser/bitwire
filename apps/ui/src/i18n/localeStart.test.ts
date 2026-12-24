import { afterEach, describe, expect, it, vi } from "vitest";

const CATALOGUE = "virtual:bitwire-catalogue";

/** `locale.ts` loaded fresh, over the catalogue module a build of the given kind would hand it. */
async function freshLocale(isStrict: boolean, english: string) {
  vi.resetModules();
  vi.doMock(CATALOGUE, () => ({ isStrict, default: { "en-US": [english] } }));
  return import("./locale");
}

afterEach(() => {
  vi.doUnmock(CATALOGUE);
  vi.resetModules();
  vi.restoreAllMocks();
});

describe("the window's language as a build starts it", () => {
  it("falls back in a release build, where a missing message shows its id instead of throwing", async () => {
    const { message, startLocale } = await freshLocale(false, "known = Known");

    expect(message("no-such-message")).toBe("no-such-message");
    startLocale({ locale: "en-US", region: "en-US" }, { lang: "", dir: "" } as HTMLElement);

    expect(message("known")).toBe("Known");
    expect(message("no-such-message")).toBe("no-such-message");
  });

  it("throws on a missing message off a release build", async () => {
    const { message } = await freshLocale(true, "known = Known");

    expect(() => message("no-such-message")).toThrow("The en-US catalogue has no message no-such-message");
  });

  it("formats numbers in en-US's region until the locale starts, whatever the machine's", async () => {
    const NumberFormat = Intl.NumberFormat;
    const regions: unknown[] = [];
    vi.spyOn(Intl, "NumberFormat").mockImplementation(function record(region?: Intl.LocalesArgument, options?: Intl.NumberFormatOptions) {
      regions.push(region);
      return new NumberFormat(region, options);
    } as typeof Intl.NumberFormat);
    const { message } = await freshLocale(true, "share = { NUMBER($done, style: \"percent\") }");

    expect(message("share", { done: 0.5 })).toBe("50%");
    expect(regions).toEqual(["en-US"]);
  });
});
