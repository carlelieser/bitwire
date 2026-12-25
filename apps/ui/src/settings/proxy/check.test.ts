import { describe, expect, it } from "vitest";

import { plain } from "../../i18n";
import { bypassEntries as checkedEntries, proxyHost, proxyPort } from "./check";

/** The check's answer with its problem as plain text, which the cases below are about. */
function bypassEntries(text: string) {
  const checked = checkedEntries(text);
  return "problem" in checked ? { problem: plain(checked.problem) } : checked;
}

const HOST_PROBLEM = "Enter a host name or address, such as proxy.example.com.";
const PORT_PROBLEM = "Enter a port from 1 to 65535.";

describe("the proxy host", () => {
  it("takes a name or an address, and trims it", () => {
    for (const text of ["proxy.example.com", "  proxy  ", "10.0.0.5", "::1", "[fd00::1]", "prøxy.example", "1.2.3", "01.2.3.4", "0x1"]) {
      expect(proxyHost(text)).toEqual({ value: text.trim() });
    }
  });

  it("reads anything else as the ruled sentence: blank, a link, a port, a path, an address that is not one", () => {
    for (const text of ["", "   ", "https://proxy.example.com", "proxy.example.com:8080", "proxy/example", "user@proxy", "a b", "999.1.1.1", "bad!host", "a..b", "proxy.example.com.", "[10.0.0.1]", "[::1]/x", "a\\b"]) {
      expect(proxyHost(text)).toEqual({ problem: HOST_PROBLEM });
    }
  });
});

describe("the proxy host, as the engine reads it", () => {
  it("counts the 253 bytes of the name as the engine does, after IDNA", () => {
    const label = "a".repeat(60);
    expect(proxyHost(`${label}.${label}.${label}.${label}`)).toEqual({ value: `${label}.${label}.${label}.${label}` });
    expect(proxyHost(`${label}.${label}.${label}.${label}.${label}`)).toEqual({ problem: HOST_PROBLEM });
    expect(proxyHost(`${"é".repeat(30)}.example`)).toEqual({ value: `${"é".repeat(30)}.example` });
  });
});

describe("the proxy port", () => {
  it("takes a whole number from 1 to 65535", () => {
    expect(proxyPort("1")).toEqual({ value: 1 });
    expect(proxyPort(" 8080 ")).toEqual({ value: 8080 });
    expect(proxyPort("65535")).toEqual({ value: 65_535 });
  });

  it("reads zero, a number past the range, and anything that is not a whole number as the ruled sentence", () => {
    for (const text of ["", "0", "65536", "-1", "80.5", "eighty", "1e3", "0x50"]) {
      expect(proxyPort(text)).toEqual({ problem: PORT_PROBLEM });
    }
  });
});

describe("the bypass list", () => {
  it("takes a host, *.domain, .domain, an address, and a range, one per line, and leaves out blank lines", () => {
    const text = "files.example.com\n*.example.org\n.example.net\n10.0.0.1\nfd00::1\n10.0.0.0/8\nfd00::/8\r\n\n  localhost  \n";
    expect(bypassEntries(text)).toEqual({ value: ["files.example.com", "*.example.org", ".example.net", "10.0.0.1", "fd00::1", "10.0.0.0/8", "fd00::/8", "localhost"] });
    expect(bypassEntries("")).toEqual({ value: [] });
  });

  it("names the first line that is none of the four forms, counted from 1 with blank lines counted", () => {
    const problem = (line: number) => ({ problem: `Line ${line} isn't a host, a *.domain, an address, or an address range.` });
    expect(bypassEntries("a.example\nhttps://b.example")).toEqual(problem(2));
    expect(bypassEntries("a.example\n\n\nb.example:8080\nc!d")).toEqual(problem(4));
    for (const bad of ["a.example/24", "10.0.0.0/33", "fd00::/129", "10.0.0.0/", "*", "*.", "host name", "999.1.1.1", "10.0.0.0/8/8"]) {
      expect(bypassEntries(`ok.example\n${bad}`)).toEqual(problem(2));
    }
  });

  it("reads each entry as the engine does where its rule is readable: an address without a leading zero, a name without an empty label, a trailing dot dropped", () => {
    for (const accepted of ["10.0.0.1", "[10.0.0.1]", "[fd00::1]", "files.example.com.", "*.example.com.", ".example.com.", "10.0.0.0/8", "fd00::/8", "xn--prxy-hra.example", "prøxy.example", "a_b.example"]) {
      expect(bypassEntries(accepted)).toEqual({ value: [accepted] });
    }
    for (const refused of ["01.2.3.4", "0x1", "1.2.3", "a..b", "01.2.3.4/8", "*.", "..", "[::1]/x", "a\\b.example", "[10.0.0.1]/8"]) {
      expect(bypassEntries(refused)).toMatchObject({ problem: expect.stringContaining("Line") });
    }
  });

  it("never puts the line's text in the message", () => {
    const checked = bypassEntries("secret-host.example!");
    expect("problem" in checked && checked.problem).not.toContain("secret-host");
  });

  it("takes 256 entries and refuses a 257th with the ruled sentence", () => {
    const lines = (count: number) => Array.from({ length: count }, (_, index) => `h${index}.example`).join("\n");
    expect(bypassEntries(lines(256))).toMatchObject({ value: expect.any(Array) });
    expect(bypassEntries(lines(257))).toEqual({ problem: "There can be at most 256 bypass entries." });
  });
});
