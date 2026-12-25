// A refused Settings number (P-157, #680): a refusal of the value is not sent
// again until the field is edited; one that was not about the value (the
// engine away, a lost connection with an unknown outcome, a store failure) is
// sent again on Enter or on leaving the field, with no edit.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import { flush, openSection } from "../testing/settingsSection";

const FIELD = "Per download";
const MESSAGE = "connections.per_job-message";

const away = () => new LinkError({ kind: "notConnected" });
const lost = () => new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" });
const storeFailed = () => new EngineError({ code: 1500, message: "the settings file is read-only", data: { kind: "storage" } });
const busy = () => new EngineError({ code: 1501, message: "the engine is busy", data: { kind: "busy" } });
const valueRefused = () => new EngineError({ code: 1104, message: "connections.per_job must not exceed connections.per_host", data: { kind: "invalid_input" } });

async function refusedWith(error: Error) {
  const session = await openSection("connections");
  const patch = vi.spyOn(session.engine, "settingsPatch");
  const field = () => screen.getByRole("spinbutton", { name: FIELD }) as HTMLInputElement;
  patch.mockRejectedValueOnce(error);
  await session.user.click(field());
  await session.user.keyboard("{ArrowUp}{Enter}");
  await flush();
  return { ...session, patch, field, shown: () => document.getElementById(MESSAGE) };
}

describe.each([
  ["the engine is away (V2)", away, "danger", "Bitwire couldn't save Per download: Bitwire isn't connected to the engine."],
  ["the outcome is unknown (V3)", lost, "warning", "Bitwire lost its connection to the engine before hearing back, so Per download may or may not have been saved. Check it once Bitwire reconnects."],
  ["the store failed (V4)", storeFailed, "danger", "Bitwire couldn't save Per download: the settings file is read-only."],
  ["the engine is busy (P-161)", busy, "danger", "Bitwire couldn't save Per download: the engine is busy."],
] as const)("a number refused because %s", (_case, error, severity, text) => {
  it("keeps the number with the refusal, and sends it again on Enter with no edit", async () => {
    const { user, patch, field, shown } = await refusedWith(error());
    expect({ severity: shown()?.dataset.severity, text: shown()?.textContent, value: field().value }).toEqual({ severity, text, value: "13" });
    expect(patch).toHaveBeenCalledTimes(1);

    await user.keyboard("{Enter}");
    await flush();

    expect(patch).toHaveBeenCalledTimes(2);
    expect(patch).toHaveBeenLastCalledWith({ "connections.per_job": 13 });
    expect(shown()).toBeNull();
  });

  it("sends it again on leaving the field", async () => {
    const { user, patch } = await refusedWith(error());

    await user.tab();
    await flush();

    expect(patch).toHaveBeenCalledTimes(2);
  });

  it("restores the saved value on Esc, and sends nothing more (V5)", async () => {
    const { user, patch, field, shown } = await refusedWith(error());

    await user.keyboard("{Escape}");
    await user.tab();
    await flush();

    expect(field().value).toBe("12");
    expect(shown()).toBeNull();
    expect(patch).toHaveBeenCalledTimes(1);
  });
});

describe("a number whose value the engine refused (V1)", () => {
  it("is not sent again on Enter or on leaving it, until it is edited", async () => {
    const { user, patch, field } = await refusedWith(valueRefused());

    await user.keyboard("{Enter}");
    await user.tab();
    await flush();

    expect(patch).toHaveBeenCalledTimes(1);
    expect(field().value).toBe("13");
  });

  it("restores the saved value on Esc (V5)", async () => {
    const { user, field } = await refusedWith(valueRefused());

    await user.keyboard("{Escape}");
    await flush();

    expect(field().value).toBe("12");
  });
});
