// What typing in a tag list does, apart from the screen.

/** The words in typed text, split at spaces and commas. */
export function wordsIn(text: string): string[] {
  return text.split(/[\s,]+/).filter((word) => word !== "");
}

export type TagKeyAction = "add" | "removeLast" | "none";

/** Enter and a comma add what was typed, except that Enter in an empty field is left to whatever holds the field, such as a form that Enter saves; Backspace in an empty field takes the last tag back. */
export function tagKeyAction(key: string, typed: string, count: number): TagKeyAction {
  if (key === "Enter" && typed.trim() === "") {
    return "none";
  }
  if (key === "Enter" || key === ",") {
    return "add";
  }
  return key === "Backspace" && typed === "" && count > 0 ? "removeLast" : "none";
}
