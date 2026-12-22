/** A key pressed while an input method composes text: it belongs to the method, not to the field. */
export function isComposingKey(event: KeyboardEvent): boolean {
  return event.isComposing;
}
