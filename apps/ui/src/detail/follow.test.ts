import { describe, expect, it, vi } from "vitest";

import { createFollower, isAtBottom, type ScrollBox } from "./follow";

/** A box 200 px high over content `scrollHeight` px high. */
function box(scrollHeight: number, scrollTop = 0): ScrollBox & { scrollHeight: number } {
  return { scrollTop, scrollHeight, clientHeight: 200 };
}

describe("createFollower", () => {
  it("keeps the bottom in view while the content grows", () => {
    const view = box(600, 400);
    const follower = createFollower(view, vi.fn());

    view.scrollHeight = 640;
    follower.changed();

    expect(view.scrollTop).toBe(640);
  });

  it("stops following when the reader scrolls up, and leaves the view alone as the content grows", () => {
    const view = box(600, 400);
    const changes = vi.fn();
    const follower = createFollower(view, changes);

    view.scrollTop = 100;
    follower.scrolled();
    view.scrollHeight = 640;
    follower.changed();

    expect(changes).toHaveBeenCalledExactlyOnceWith(false);
    expect(view.scrollTop).toBe(100);
  });

  it("follows again when the content shrinks until nothing is below the view", () => {
    const view = box(600, 400);
    const changes = vi.fn();
    const follower = createFollower(view, changes);
    view.scrollTop = 0;
    follower.scrolled();

    view.scrollHeight = 150;
    follower.changed();

    expect(changes.mock.calls).toEqual([[false], [true]]);
  });

  it("jumps to the latest entry and follows again", () => {
    const view = box(600, 400);
    const changes = vi.fn();
    const follower = createFollower(view, changes);
    view.scrollTop = 100;
    follower.scrolled();

    follower.jump();

    expect(view.scrollTop).toBe(600);
    expect(changes.mock.calls).toEqual([[false], [true]]);
  });

  it("follows again when the reader scrolls back to the bottom", () => {
    const view = box(600, 400);
    const changes = vi.fn();
    const follower = createFollower(view, changes);
    view.scrollTop = 100;
    follower.scrolled();
    view.scrollTop = 399;
    follower.scrolled();

    expect(changes.mock.calls).toEqual([[false], [true]]);
  });
});

describe("isAtBottom", () => {
  it("allows a few pixels for fractional positions", () => {
    expect(isAtBottom(box(600, 397))).toBe(true);
    expect(isAtBottom(box(600, 390))).toBe(false);
  });
});
