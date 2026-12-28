import type { Accessor } from "solid-js";

import { aboutOther, isAboutCategory, type Leaf, type Problem } from "./problems";
import { message } from "../../i18n";

export function sheetProblems(problems: Accessor<readonly Problem[]>, id: Accessor<string>) {
  const engineProblem = (leaf: Leaf) => problems().find((problem) => problem.leaf === leaf && problem.id === id())?.text;
  const wholeProblem = () => problems().find((problem) => problem.leaf === undefined && (problem.id === undefined || problem.id === id()))?.text;
  const isWholeUnknown = () => problems().some((problem) => problem.isUnknown === true && problem.leaf === undefined && (problem.id === undefined || problem.id === id()));
  const otherProblem = () => {
    const found = problems().find((problem) => isAboutCategory(problem) && problem.id !== id());
    return found === undefined ? undefined : message("settings-categories-nothing-saved", { about: aboutOther(found) });
  };
  return { engineProblem, wholeProblem, isWholeUnknown, otherProblem };
}
