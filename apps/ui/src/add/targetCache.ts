// What the add dialog made for one target (a row's section, or a batch's),
// kept while the things it was made from are the same ones, so an edit to
// one target's form makes and checks that target's view again and no other.

export interface TargetCache<T> {
  /** The value made from `from`, made again only when one of them is another. */
  get: (target: string, from: readonly unknown[], make: () => T) => T;
  /** Drops the targets not kept. */
  forget: (isKept: (target: string) => boolean) => void;
}

const isSame = (left: readonly unknown[], right: readonly unknown[]) => left.length === right.length && left.every((each, index) => each === right[index]);

export function createTargetCache<T>(): TargetCache<T> {
  const kept = new Map<string, { from: readonly unknown[]; value: T }>();
  return {
    get: (target, from, make) => {
      const found = kept.get(target);
      if (found !== undefined && isSame(found.from, from)) {
        return found.value;
      }
      const value = make();
      kept.set(target, { from, value });
      return value;
    },
    forget: (isKept) => [...kept.keys()].filter((target) => !isKept(target)).forEach((target) => kept.delete(target)),
  };
}
