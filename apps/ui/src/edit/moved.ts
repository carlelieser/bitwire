// A value the person changed that has since moved in the job: Save would
// overwrite it (FEATURES §5 "Job editor").

export function createBaselines() {
  const starts = new Map<string, string>();
  return {
    touch: (key: string, start: string) => {
      if (!starts.has(key)) {
        starts.set(key, start);
      }
    },
    release: (key: string) => void starts.delete(key),
    /** The job's value now when it is neither what the field started with nor what was typed; nothing when it has not moved. */
    movedTo: (key: string, now: string, typed: string | undefined): string | undefined => {
      const start = starts.get(key);
      const hasMoved = typed !== undefined && start !== undefined && now !== start && now !== typed;
      return hasMoved && now !== "" ? now : undefined;
    },
  };
}
