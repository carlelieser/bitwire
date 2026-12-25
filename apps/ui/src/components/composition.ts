const COMPOSITION_KEY_CODE = 229;

/** Safari and WKWebView end the composition before the committing Enter is delivered, so `isComposing` is already false; the key code still says 229. */
export function isComposingKey(event: KeyboardEvent): boolean {
  return event.isComposing || event.keyCode === COMPOSITION_KEY_CODE;
}
