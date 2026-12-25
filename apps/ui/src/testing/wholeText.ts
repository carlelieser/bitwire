// A text matcher for a sentence whose values sit in elements of their own: it
// finds the innermost element whose whole text is the sentence, where the
// default matcher reads only an element's own text nodes.

/** Matches the innermost element whose text content is `text` (a string) or fits `text` (a pattern). */
export function wholeText(text: string | RegExp): (content: string, element: Element | null) => boolean {
  const fits = (found: string) => (typeof text === "string" ? found === text : text.test(found));
  return (_content, element) => element !== null && fits(element.textContent ?? "") && [...element.children].every((child) => !fits(child.textContent ?? ""));
}
