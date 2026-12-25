// An engine that takes its time over every settings change, as one that is
// held does: a confirmation that waits on it can be seen waiting.

type Change = (...params: unknown[]) => Promise<unknown>;

const METHODS = ["settingsPatch", "settingsReset"];

/** Replaces the engine's settings changes with ones that answer after `ms`; at once when `ms` is absent. */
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
