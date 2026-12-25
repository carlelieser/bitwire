// The default text matcher reads only an element's own text nodes, which misses
// a sentence whose values sit in child elements.

export function wholeText(text: string | RegExp): (content: string, element: Element | null) => boolean {
  const fits = (found: string) => (typeof text === "string" ? found === text : text.test(found));
  return (_content, element) => element !== null && fits(element.textContent ?? "") && [...element.children].every((child) => !fits(child.textContent ?? ""));
}
