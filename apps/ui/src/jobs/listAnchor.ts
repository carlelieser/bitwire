// The job a list read from the top looks for, so the view goes back to it:
// the job in view before lost events, or the one the last list was on
// before the engine went away (FEATURES §5 "Reading the list").

export interface Anchor {
  id: string;
  /** How far the order is read looking for it before the view gives up and goes to the top. */
  until: number;
}

export class ViewAnchor {
  private anchor: Anchor | null = null;

  set(anchor: Anchor | null): void {
    this.anchor = anchor;
  }

  /** How far the order must be read for the search: -1 when there is none. */
  get until(): number {
    return this.anchor?.until ?? -1;
  }

  /** The index to go to, once the job is in the order or the search is over; `null` while it goes on or when there is none. */
  found(held: { indexOf: (id: string) => number; length: number }, isComplete: boolean): number | null {
    if (this.anchor === null) {
      return null;
    }
    const index = held.indexOf(this.anchor.id);
    if (index < 0 && !isComplete && held.length <= this.anchor.until) {
      return null;
    }
    this.anchor = null;
    return Math.max(0, index);
  }
}
