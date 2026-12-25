// An engine that takes its time over every change a confirmation waits on, as
// a held one does: the question can be seen waiting.

type Change = (...params: unknown[]) => Promise<unknown>;

/** Settings changes, removing jobs (Clear completed, Remove), re-downloading, and deleting a queue. */
const METHODS = ["settingsPatch", "settingsReset", "jobRemove", "jobRetry", "queueRemove"];

/** Replaces those changes of the engine with ones that answer after `ms`; at once when `ms` is absent. */
export function slowSettings(engine: object, ms: number | undefined): void {
  if (ms === undefined) {
    return;
  }
  for (const name of METHODS) {
    const change = Reflect.get(engine, name) as Change;
    Reflect.set(engine, name, async (...params: unknown[]) => {
      await new Promise((done) => setTimeout(done, ms));
      return change.apply(engine, params);
    });
  }
}
