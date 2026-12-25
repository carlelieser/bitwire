// Settings that have to fit together (P-159, #558): the alert a start's left-out pair or set-aside category puts at the top of its section, and the words of a write refused because of the other setting.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { flush, openSection } from "../testing/settingsSection";

const PAIR_ALERT = "Your saved Show stalled after and Silent server timeout don't fit together, so Bitwire isn't using them. Change one of them so they fit.";
const CLASH_ALERT = "One of your categories is named Video, like a built-in category, so Bitwire isn't using the built-in Video. Rename yours to use both.";

const stall = () => screen.getByRole("spinbutton", { name: "Show stalled after" }) as HTMLInputElement;

async function enterStall(text: string) {
  const session = await openSection("connections", "pair-left-out");
  await session.user.clear(stall());
  await session.user.type(stall(), `${text}{Enter}`);
  await flush();
  return session;
}

describe("a pair of settings the start left out", () => {
  it("is said in an alert at the top of the section that holds it, with the values in force in the fields", async () => {
    await openSection("connections", "pair-left-out");

    expect(screen.getByText(PAIR_ALERT)).toBeTruthy();
    expect(stall().value).toBe("10");
  });

  it("is not said in a section that holds neither", async () => {
    await openSection("downloads", "pair-left-out");

    expect(screen.queryByText(PAIR_ALERT)).toBeNull();
  });

  it("refuses a time past the other's stored value, naming it and where it is from", async () => {
    const { engine } = await enterStall("20");

    expect(screen.getByText("This can't be more than Silent server timeout, which is 15s in your settings.")).toBeTruthy();
    expect((await engine.settingsGet())["connections.stall_after"]).toBe("10s");
    expect(screen.getByText(PAIR_ALERT)).toBeTruthy();
  });

  it("goes once a write makes the pair valid, which brings the saved pair into force", async () => {
    const { engine } = await enterStall("5");

    const view = await engine.settingsGet();
    expect(view["connections.stall_after"]).toBe("5s");
    expect(view["connections.read_timeout"]).toBe("15s");
    expect(view.startWarnings).toBeUndefined();
    expect(screen.queryByText(PAIR_ALERT)).toBeNull();
  });
});

describe("a built-in category set aside for the person's", () => {
  it("is said in an alert at the top of Categories", async () => {
    await openSection("categories", "category-set-aside");

    expect(screen.getByText(CLASH_ALERT)).toBeTruthy();
  });

  it("is not said in another section", async () => {
    await openSection("connections", "category-set-aside");

    expect(screen.queryByText(CLASH_ALERT)).toBeNull();
  });
});
