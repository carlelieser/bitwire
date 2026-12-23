// The ids the job list's window has read, in the list's order (FEATURES §5
// "Reading the list"): a page is pushed on, an id is found by a map rather
// than a search, and a removal only marks its place, the marks being swept
// out together the next time the order is read, so a burst of removals costs
// one pass over the order rather than one each. What `ids` hands out is
// never changed in place but by a push. Every change is told, so whoever
// shows the order looks again at what it lacks however the order changed.

/** Counts the work done on the order, in ids visited, so a test can bound it. */
export interface Meter {
  count(steps: number): void;
}

export const NO_METER: Meter = { count: () => undefined };

export class IdOrder {
  private readonly meter: Meter;
  /** Told after each change of the order: ids added, taken out, or the order replaced. */
  private readonly onChange: () => void;
  /** The order, with `null` where a removed id was until the next sweep. */
  private slots: Array<string | null> = [];
  /** Each id's place in `slots`. */
  private readonly places = new Map<string, number>();
  private holes = 0;
  /** `slots` was handed out by `ids`: it is copied before a place in it is marked, so what was handed out never shows a mark. */
  private isShared = false;

  constructor(meter: Meter, onChange: () => void = () => undefined) {
    this.meter = meter;
    this.onChange = onChange;
  }

  get length(): number {
    return this.slots.length - this.holes;
  }

  has(id: string): boolean {
    return this.places.has(id);
  }

  /** The order; the same array until the order next changes. */
  ids(): readonly string[] {
    this.sweep();
    this.isShared = true;
    return this.slots as string[];
  }

  /** The id's index in the order; -1 when it is not in it. */
  indexOf(id: string): number {
    if (!this.places.has(id)) {
      return -1;
    }
    this.sweep();
    return this.places.get(id) as number;
  }

  /** Puts the ids not already in the order after its last. */
  append(ids: readonly string[]): void {
    const before = this.slots.length;
    for (const id of ids) {
      if (!this.places.has(id)) {
        this.places.set(id, this.slots.length);
        this.slots.push(id);
      }
    }
    this.meter.count(ids.length);
    if (this.slots.length > before) {
      this.onChange();
    }
  }

  /** Takes the id out; returns whether it was in the order. */
  remove(id: string): boolean {
    const place = this.places.get(id);
    if (place === undefined) {
      return false;
    }
    if (this.isShared) {
      this.slots = [...this.slots];
      this.isShared = false;
      this.meter.count(this.slots.length);
    }
    this.slots[place] = null;
    this.places.delete(id);
    this.holes += 1;
    this.meter.count(1);
    this.onChange();
    return true;
  }

  /** The order becomes `order`, whose ids are distinct. */
  replace(order: readonly string[]): void {
    this.slots = [...order];
    this.isShared = false;
    this.places.clear();
    this.slots.forEach((id, place) => this.places.set(id as string, place));
    this.holes = 0;
    this.meter.count(order.length);
    this.onChange();
  }

  clear(): void {
    this.replace([]);
  }

  private sweep(): void {
    if (this.holes === 0) {
      return;
    }
    const kept: string[] = [];
    for (const id of this.slots) {
      if (id !== null) {
        this.places.set(id, kept.length);
        kept.push(id);
      }
    }
    this.meter.count(this.slots.length);
    this.slots = kept;
    this.holes = 0;
  }
}
