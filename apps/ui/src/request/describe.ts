/** The `aria-describedby` for the ids that apply: those given, or nothing. */
export function describedBy(...ids: readonly (string | undefined)[]): string | undefined {
  const present = ids.filter((id) => id !== undefined);
  return present.length === 0 ? undefined : present.join(" ");
}
