import { describe, expect, it } from "vitest";
import { buildLabel, renderReport, type RunIdentity } from "./report.ts";

const IDENTITY: RunIdentity = {
  mainCommit: "abcdef12",
  platform: "linux",
  osVersion: "Ubuntu 26.04.1",
  snapshot: "qa-base",
  harnessCommit: "12345678",
  build: "/Users/someone/Projects/bitwire-qa/builds/abcdef12/linux-arm64",
  startedAt: "2026-12-24T0000",
  beside: "nothing",
};

describe("a report never carries the host's folders", () => {
  it("prints the build from its builds folder on", () => {
    expect(renderReport(IDENTITY, [])).toContain("- Build: builds/abcdef12/linux-arm64\n");
  });

  it("holds no absolute host path", () => {
    const report = renderReport({ ...IDENTITY, build: "C:\\Users\\someone\\qa\\builds\\abcdef12\\windows-arm64" }, []);
    expect(renderReport(IDENTITY, []) + report).not.toMatch(/\/Users\/|\/home\/(?!qa\/)|[A-Za-z]:\\/);
  });

  it("keeps the last two folders of a build kept elsewhere", () => {
    expect(buildLabel("/srv/out/abcdef12/linux-arm64/")).toBe("abcdef12/linux-arm64");
  });

  it("names the earlier build without the host's folders, and only when one is set", () => {
    const withOlder = renderReport({ ...IDENTITY, olderBuild: "/Users/someone/Projects/bitwire-qa/builds/0123abcd/linux-arm64" }, []);
    expect(withOlder).toContain("made: builds/0123abcd/linux-arm64");
    expect(withOlder).not.toContain("/Users/");
    expect(renderReport(IDENTITY, [])).not.toContain("Earlier build");
  });
});

describe("the welcome flow skipped at launch", () => {
  const result = (id: string, welcomeSkips?: number) => ({ id, title: "a scenario", checks: [], isGoalReached: true, ...(welcomeSkips === undefined ? {} : { welcomeSkips }) });

  it("is named in the header, per scenario that skipped it", () => {
    const report = renderReport(IDENTITY, [result("QA-ADD-01", 1), result("QA-WEL-01"), result("QA-RES-01", 2)]);
    expect(report).toContain("- Welcome flow skipped at launch (**Skip setup**, by the harness): QA-ADD-01, QA-RES-01\n");
  });

  it("names a scenario whose launch never showed which screen it was", () => {
    const report = renderReport(IDENTITY, [{ ...result("QA-APP-22"), undecidedLaunches: 1 }, result("QA-ADD-01", 1)]);
    expect(report).toContain("within 30 s, and the scenario went on: QA-APP-22\n");
  });

  it("is not mentioned when no launch showed the flow", () => {
    expect(renderReport(IDENTITY, [result("QA-ADD-01")])).not.toMatch(/Welcome flow|went on/);
  });
});
