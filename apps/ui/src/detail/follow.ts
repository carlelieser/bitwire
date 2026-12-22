// Following a log: stay at the bottom while it grows, until the reader scrolls up.

export interface ScrollBox {
  scrollTop: number;
  readonly scrollHeight: number;
  readonly clientHeight: number;
}

/** Fractional scroll positions leave the bottom a pixel or two away. */
const BOTTOM_SLACK = 4;

export function isAtBottom(box: ScrollBox): boolean {
  return box.scrollHeight - box.scrollTop - box.clientHeight <= BOTTOM_SLACK;
}

export function createFollower(box: ScrollBox, onChange: (isFollowing: boolean) => void) {
  let isFollowing = true;
  const set = (next: boolean) => {
    if (next !== isFollowing) {
      isFollowing = next;
      onChange(next);
    }
  };
  const toBottom = () => {
    box.scrollTop = box.scrollHeight;
  };
  return {
    /** The reader scrolled, or the box changed size. */
    scrolled: () => set(isAtBottom(box)),
    /** The content changed; content that no longer reaches past the box has nothing below it to jump to. */
    changed: () => {
      if (isFollowing) {
        toBottom();
      } else {
        set(isAtBottom(box));
      }
    },
    /** Jump to latest, or a new job's log. */
    jump: () => {
      toBottom();
      set(true);
    },
  };
}
