// The preview engine's rules follow the cases shared with the engine
// (`planFacts` in api/plugin-ui-cases.json): the same facts plan the same
// steps at the plan and the add, and a first response that differs plans
// the final pipeline by the true facts, keeping the options of the steps
// that remain.

import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/plugin-ui-cases.json";
import { finalPipeline, judge, type PlanFacts, type ResponseFacts, type Rule } from "./fakeRules";

interface PlanFactsCase {
  about: string;
  rules: Rule[];
  row: Omit<PlanFacts, "queue" | "source">;
  queue: string;
  source: string;
  planned: { rule: string | null; steps: string[] };
  response: ResponseFacts;
  stepOptions: Record<string, unknown>;
  final: { rule: string | null; steps: string[]; stepOptions: Record<string, unknown> };
}

const cases = (sharedCases as unknown as { planFacts: PlanFactsCase[] }).planFacts;

describe("the preview engine's rules", () => {
  it.each(cases)("plan facts: $about", (entry) => {
    const facts: PlanFacts = { ...entry.row, queue: entry.queue, source: entry.source };
    expect(judge(entry.rules, facts)).toEqual(entry.planned);
    expect(finalPipeline(entry.rules, facts, entry.response, entry.stepOptions)).toEqual(entry.final);
  });
});
