// The preview engine's rules for plugin steps (FEATURES F-3.6): judged on
// the facts an add carries, the same `job.planSteps` takes, and once more on
// the job's own first response when it gives other facts, as `planFacts` in
// api/plugin-ui-cases.json says. Steps are `plugin:<id>/<name>` keys. Pure.

export interface RuleMatch {
  host?: string;
  path?: string;
  ext?: readonly string[];
  mime?: string;
  size?: { min?: number; max?: number };
  source?: string;
  category?: string;
  queue?: string;
}

export interface Rule {
  name: string;
  match: RuleMatch;
  post: readonly string[];
}

/** What the rules are judged on: the row as the add carries it, the call's queue, and the connection's source. */
export interface PlanFacts {
  input: string;
  name?: string;
  suggestedName?: string;
  mime?: string;
  size?: number;
  category?: string;
  queue?: string;
  source: string;
}

/** What the job's own first response found. */
export type ResponseFacts = Pick<PlanFacts, "mime" | "size" | "suggestedName">;

export interface Judged {
  rule: string | null;
  steps: readonly string[];
}

const extOf = (facts: PlanFacts) => {
  const name = facts.name ?? facts.suggestedName ?? URL.parse(facts.input)?.pathname.split("/").pop() ?? "";
  const dot = name.lastIndexOf(".");
  return dot < 1 ? undefined : name.slice(dot + 1).toLowerCase();
};

const isGlob = (pattern: string, value: string) => (pattern.endsWith("/*") ? value.startsWith(pattern.slice(0, -1)) : value === pattern);
const isHost = (pattern: string, host: string) => (pattern.startsWith("*.") ? host.endsWith(pattern.slice(1)) : host === pattern);
const isWithin = (bounds: NonNullable<RuleMatch["size"]>, size: number) => size >= (bounds.min ?? 0) && size <= (bounds.max ?? Number.POSITIVE_INFINITY);

/** Each match key's test, given its fact; a key the row has no fact for does not hold. */
function holdsAll(match: RuleMatch, facts: PlanFacts): boolean {
  const url = URL.parse(facts.input);
  const ext = extOf(facts);
  const tests: readonly (readonly [unknown, () => boolean])[] = [
    [match.host, () => url !== null && isHost(match.host as string, url.hostname)],
    [match.path, () => url !== null && new RegExp(match.path as string).test(url.pathname)],
    [match.ext, () => ext !== undefined && (match.ext as readonly string[]).includes(ext)],
    [match.mime, () => facts.mime !== undefined && isGlob(match.mime as string, facts.mime)],
    [match.size, () => facts.size !== undefined && isWithin(match.size as NonNullable<RuleMatch["size"]>, facts.size)],
    [match.source, () => facts.source === match.source],
    [match.category, () => facts.category === match.category],
    [match.queue, () => facts.queue === match.queue],
  ];
  return tests.every(([key, test]) => key === undefined || test());
}

/** The first rule that matches, and its steps; none and no steps when none does. */
export function judge(rules: readonly Rule[], facts: PlanFacts): Judged {
  const found = rules.find((rule) => holdsAll(rule.match, facts));
  return found === undefined ? { rule: null, steps: [] } : { rule: found.name, steps: found.post };
}

const differs = (facts: PlanFacts, response: ResponseFacts) => (["mime", "size", "suggestedName"] as const).some((key) => response[key] !== undefined && response[key] !== facts[key]);

/** The job's final pipeline: judged again on the true facts when its first response differs, with the step options sent kept for the steps it holds. */
export function finalPipeline(rules: readonly Rule[], facts: PlanFacts, response: ResponseFacts, stepOptions: Readonly<Record<string, unknown>>) {
  const judged = judge(rules, differs(facts, response) ? { ...facts, ...response } : facts);
  const kept = Object.entries(stepOptions).filter(([step]) => judged.steps.includes(step));
  return { ...judged, stepOptions: Object.fromEntries(kept) };
}
