// Restore defaults when the connection closed before the engine answered
// (P-142, #577 item 2): the question stays open and says so, as a warning.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { LinkError } from "../engine/errors";
import { holdCalls } from "../testing/categoriesSection";
import { useBrowserFocus } from "../testing/browserFocus";
import { flush, openSection } from "../testing/settingsSection";

useBrowserFocus();

const dialog = () => screen.queryByRole("alertdialog");
const button = (name: string) => within(screen.getByRole("alertdialog")).getByRole("button", { name }) as HTMLButtonElement;
const lost = () => new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false });
const WORDS = "Bitwire lost its connection to the engine before hearing back, so Downloads's defaults may or may not have been restored. Check them once Bitwire reconnects.";

async function lostBeforeTheAnswer() {
  const section = await openSection("downloads");
  const calls = holdCalls(section.engine, "settingsReset");
  await section.user.click(screen.getByRole("button", { name: "Restore defaults" }));
  await section.user.click(button("Restore"));
  calls.refuse(0, lost());
  await flush();
  return { ...section, calls };
}

describe("Restore defaults whose answer never came", () => {
  it("stays open and says in the warning style that the defaults may or may not have been restored", async () => {
    await lostBeforeTheAnswer();

    const status = within(screen.getByRole("alertdialog")).getByRole("status");
    expect(dialog()).not.toBeNull();
    expect(status.textContent?.replace(/[\u2066-\u2069]/g, "")).toBe(WORDS);
    expect(status.closest("[data-severity]")?.getAttribute("data-severity")).toBe("warning");
  });

  it("puts the focus on Keep, which works again, and shows nothing beside the button once it is kept", async () => {
    const { user } = await lostBeforeTheAnswer();

    expect(document.activeElement).toBe(button("Keep"));
    expect(button("Keep").disabled).toBe(false);
    await user.click(button("Keep"));

    expect(dialog()).toBeNull();
    expect(document.querySelector(".settings-restore")?.textContent).toBe("Restore defaults");
    expect(document.querySelector("#restore-message")).toBeNull();
  });

  it("restores again once the engine is back, as restoring twice is safe", async () => {
    const { user, calls } = await lostBeforeTheAnswer();

    await user.click(button("Restore"));
    expect(button("Restoring…").getAttribute("aria-busy")).toBe("true");
    calls.answer(1);
    await flush();

    expect(calls.asked).toHaveLength(2);
    expect(dialog()).toBeNull();
  });
});
