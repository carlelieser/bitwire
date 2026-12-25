// What the engine refused, as the open sheet shows it: under its own fields,
// as an alert for the whole category, or as an alert about another category.

import type { Accessor } from "solid-js";

import { aboutOther, isAboutCategory, type Leaf, type Problem } from "./problems";

export function sheetProblems(problems: Accessor<readonly Problem[]>, id: Accessor<string>) {
  const engineProblem = (leaf: Leaf) => problems().find((problem) => problem.leaf === leaf && problem.id === id())?.text;
  const wholeProblem = () => problems().find((problem) => problem.leaf === undefined && (problem.id === undefined || problem.id === id()))?.text;
  const isWholeUnknown = () => problems().some((problem) => problem.isUnknown === true && problem.leaf === undefined && (problem.id === undefined || problem.id === id()));
  const otherProblem = () => {
    const found = problems().find((problem) => isAboutCategory(problem) && problem.id !== id());
    return found === undefined ? undefined : `Nothing was saved. ${aboutOther(found)} Close this sheet and fix it in its row.`;
  };
  return { engineProblem, wholeProblem, isWholeUnknown, otherProblem };
}
