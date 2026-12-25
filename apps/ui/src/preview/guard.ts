/** The files, by name, whose text holds `marker`. */
export function filesHolding(files: Readonly<Record<string, string>>, marker: string): string[] {
  return Object.keys(files).filter((name) => files[name]?.includes(marker) === true).sort();
}
