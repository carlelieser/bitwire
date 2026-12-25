export function wordsIn(text: string): string[] {
  return text.split(/[\s,]+/).filter((word) => word !== "");
}

export type TagKeyAction = "add" | "removeLast" | "none";

/** Enter in an empty field is left to whatever holds the field, such as a form that Enter saves. */
export function tagKeyAction(key: string, typed: string, count: number): TagKeyAction {
  if (key === "Enter" && typed.trim() === "") {
    return "none";
  }
  if (key === "Enter" || key === ",") {
    return "add";
  }
  return key === "Backspace" && typed === "" && count > 0 ? "removeLast" : "none";
}
