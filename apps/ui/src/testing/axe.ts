// Runs axe-core over the rendered page and fails on any violation.
// jsdom has no layout, so rules that need computed geometry (for example
// colour contrast) are not evaluated here; they still need a real-browser check.

import "axe-core/axe.js";
import { vi } from "vitest";

interface AxeViolation {
  id: string;
  help: string;
  impact: string | null;
  nodes: { html: string }[];
}

type AxeRun = (context: Element, options?: { resultTypes?: string[] }) => Promise<{ violations: AxeViolation[] }>;

function runAxe(): Promise<{ violations: AxeViolation[] }> {
  const axe = (globalThis as unknown as { axe: { run: AxeRun } }).axe;
  return axe.run.bind(axe)(document.body, { resultTypes: ["violations"] });
}

export async function expectNoAxeViolations(): Promise<void> {
  // axe waits on a timer, which the fake clock installed for the tests never advances.
  vi.useRealTimers();
  try {
    const results = await runAxe();
    if (results.violations.length > 0) {
      const listed = results.violations.map((violation) => `${violation.id} (${violation.impact ?? "unknown"}): ${violation.help} — ${violation.nodes.map((node) => node.html).join(", ")}`).join("\n");
      throw new Error(`axe found ${results.violations.length} violation(s):\n${listed}`);
    }
  } finally {
    vi.useFakeTimers();
  }
}
