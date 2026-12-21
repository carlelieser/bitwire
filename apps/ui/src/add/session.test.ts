import { describe, expect, it } from "vitest";

import { createAddSession } from "./session";

describe("the add session", () => {
  it("opens with the text and the queue it was given, and forgets them on close", () => {
    const session = createAddSession();

    session.open("https://a.example/x", "q2");

    expect(session.initial()).toBe("https://a.example/x");
    expect(session.queue()).toBe("q2");
    expect(session.isOpen()).toBe(true);
    session.close();
    expect(session.isOpen()).toBe(false);
  });

  it("opens on offered text when closed, and passes it on when open", () => {
    const session = createAddSession();

    session.offer("https://a.example/one");
    expect(session.initial()).toBe("https://a.example/one");
    expect(session.arrival()).toBeUndefined();

    session.offer("https://a.example/two");
    expect(session.arrival()).toEqual({ id: 1, text: "https://a.example/two" });
    session.offer("https://a.example/two");
    expect(session.arrival()?.id).toBe(2);
  });

  it("opens an empty dialog for empty offered text, and ignores it when open", () => {
    const session = createAddSession();

    session.offer("");
    expect(session.initial()).toBe("");

    session.offer("  ");
    expect(session.arrival()).toBeUndefined();
  });
});
