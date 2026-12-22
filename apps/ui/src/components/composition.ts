/** What a key reports while an input method composes, when the event does not say so itself. */
const COMPOSITION_KEY_CODE = 229;

/**
 * A key pressed while an input method composes text: it belongs to the method, not to the field.
 * Safari and WKWebView end the composition before the Enter that commits it is delivered, so
 * `isComposing` is already false there; the key code still says 229.
 */
export function isComposingKey(event: KeyboardEvent): boolean {
  return event.isComposing || event.keyCode === COMPOSITION_KEY_CODE;
}
