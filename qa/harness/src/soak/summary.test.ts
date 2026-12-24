import { describe, expect, it } from "vitest";
import type { SessionRecord } from "./session.ts";
import { countSessions, gateLines, renderSummary } from "./summary.ts";

function session(number: number, extra: Partial<SessionRecord> = {}): SessionRecord {
  return { number, workload: "W1", quit: "quit", jobsStarted: 1, jobsCompleted: 1, crashRecords: [], ...extra };
}

function sessions(count: number, broken: Record<number, Partial<SessionRecord>> = {}): SessionRecord[] {
  return Array.from({ length: count }, (_, index) => session(index + 1, broken[index + 1]));
}

describe("soak counts", () => {
  it("counts a session with a finding at the next start as not crash-free", () => {
    const counts = countSessions(sessions(3, { 2: { laterFinding: "interrupted at this start: j1" } }));
    expect(counts).toMatchObject({ sessions: 3, crashFree: 2 });
  });

  it("counts a hang apart, without making the session a crash", () => {
    const counts = countSessions(sessions(2, { 1: { hang: "quit: still running" } }));
    expect(counts).toMatchObject({ crashFree: 2, hangs: 1 });
  });

  it("flags an OS crash record in a crash-free session as unmatched", () => {
    const counts = countSessions(sessions(2, { 2: { crashRecords: ["bitwired core"] } }));
    expect(counts.unmatchedCrashRecords).toBe(1);
  });
});

describe("soak gate", () => {
  it("passes v0.1 at 5 sessions not crash-free in 1,001, and fails at 6", () => {
    const five = Object.fromEntries([1, 2, 3, 4, 5].map((n) => [n, { finding: "engine ended" }]));
    const six = { ...five, 6: { finding: "engine ended" } };
    expect(gateLines(countSessions(sessions(1001, five)), "v0.1")[0]).toMatch(/996 of 1001 \(99\.5 %\) .* PASS \|$/);
    expect(gateLines(countSessions(sessions(1001, six)), "v0.1")[0]).toMatch(/995 of 1001 \(99\.4 %\) .* FAIL \|$/);
  });

  it("fails v1.0 at 2 sessions not crash-free in 1,001", () => {
    const two = { 7: { finding: "ui ended" }, 9: { laterFinding: "interrupted" } };
    expect(gateLines(countSessions(sessions(1001, two)), "v1.0")[0]).toMatch(/FAIL \|$/);
  });

  it("scores downloads against their own target", () => {
    const records = sessions(100, { 1: { jobsCompleted: 0 }, 2: { jobsCompleted: 0 }, 3: { jobsCompleted: 0 } });
    expect(gateLines(countSessions(records), "v0.1")[1]).toMatch(/97 of 100 \(97\.0 %\) .* PASS \|$/);
    expect(gateLines(countSessions(records), "v1.0")[1]).toMatch(/FAIL \|$/);
  });

  it("fails a soak that ran no sessions", () => {
    expect(gateLines(countSessions([]), "v0.1")[0]).toMatch(/0 of 0 \(—\) .* FAIL \|$/);
  });
});

describe("soak summary", () => {
  it("shortens a failed guest command to its step and its error", () => {
    const hang = "guest command failed: busctl call X: Command failed: ssh -p 2222 -i key qa@127.0.0.1 busctl call X\nCall failed: id not found\n";
    const text = renderSummary({ title: "Soak", tier: "v0.1", note: "" }, sessions(1, { 1: { hang } }));
    expect(text).toContain("- Session 1 (W1, quit quit): guest command failed: busctl call X … Call failed: id not found");
  });

  it("lists each session that was not crash-free with its workload and findings", () => {
    const text = renderSummary({ title: "Soak", tier: "v0.1", note: "dry run" }, sessions(2, { 2: { workload: "W2", finding: "bitwired 41 ended before the quit" } }));
    expect(text).toContain("- Session 2 (W2, quit quit): bitwired 41 ended before the quit");
  });
});
