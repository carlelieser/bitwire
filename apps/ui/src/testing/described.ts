// What a screen reader reads as a control's description: the text of each
// element its `aria-describedby` names.

export function describedBy(control: Element): string {
  const ids = (control.getAttribute("aria-describedby") ?? "").split(" ").filter((id) => id !== "");
  return ids.map((id) => document.getElementById(id)?.textContent ?? "").join(" ");
}
