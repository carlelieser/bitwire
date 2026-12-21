import { describe, expect, it } from "vitest";

import type { CopiedLink } from "./links";
import { createManualClock } from "./manualClock";
import { createOfferLedger, linksToOffer, REOFFER_MS } from "./offers";

function link(name: string): CopiedLink {
  return { url: `https://a.example/${name}`, filename: name, host: "a.example" };
}

function setup(jobs: string[] = []) {
  const clock = createManualClock();
  const ledger = createOfferLedger(clock.now);
  const offer = (...names: string[]) => linksToOffer(names.map(link), { ledger, isJob: (url) => jobs.includes(url) });
  return { clock, offer };
}

describe("which copied links are offered", () => {
  it("offers a link the first time", () => {
    expect(setup().offer("a.iso")).toEqual([link("a.iso")]);
  });

  it("does not offer a link again within ten minutes", async () => {
    const { clock, offer } = setup();
    offer("a.iso");

    await clock.advance(REOFFER_MS - 1);

    expect(offer("a.iso")).toEqual([]);
  });

  it("offers it again once ten minutes have passed", async () => {
    const { clock, offer } = setup();
    offer("a.iso");

    await clock.advance(REOFFER_MS);

    expect(offer("a.iso")).toEqual([link("a.iso")]);
  });

  it("counts ten minutes from the last offer, not from a refused one", async () => {
    const { clock, offer } = setup();
    offer("a.iso");
    await clock.advance(REOFFER_MS - 1000);
    offer("a.iso");
    await clock.advance(2000);

    expect(offer("a.iso")).toEqual([link("a.iso")]);
  });

  it("does not offer a link a job already has, and does not count that as an offer", () => {
    const { offer } = setup(["https://a.example/a.iso"]);

    expect(offer("a.iso")).toEqual([]);
  });

  it("offers the rest of several links when some were offered", () => {
    const { offer } = setup(["https://a.example/b.iso"]);
    offer("a.iso");

    expect(offer("a.iso", "b.iso", "c.iso")).toEqual([link("c.iso")]);
  });
});
