import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { Shell } from "../shell";
import { SCENARIOS } from "../preview/scenario";
import { StartFailed } from "./StartFailed";

const shell = {
  updateStatus: () => Promise.resolve({ kind: "idle" }),
  onUpdateStatus: () => () => undefined,
} as unknown as Shell;

describe("the Start failed screen", () => {
  it("tells a policy failure to the administrator, with a restart and no default-settings action", () => {
    const connection = SCENARIOS["start-failed-policy"].connection;
    if (connection.kind !== "refused") {
      throw new Error("the scenario refuses the start");
    }

    render(() => <StartFailed failure={{ kind: "failed", cause: connection.cause, reason: connection.reason }} shell={shell} onRestart={() => undefined} />);

    expect(screen.getByRole("alert").textContent).toContain("Your organization's policy for Bitwire can't be applied: /etc/bitwire/policy.toml: connections.per_job must be 1 to 32. Contact your administrator.");
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(["Restart engine"]);
  });
});
