// The window being shown again, for what the shell held back while it was hidden.

/** Calls `heard` each time the window becomes visible. */
export function onWindowShown(heard: () => void): () => void {
  const check = () => document.visibilityState === "visible" && heard();
  document.addEventListener("visibilitychange", check);
  return () => document.removeEventListener("visibilitychange", check);
}
