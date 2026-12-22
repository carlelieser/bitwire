import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { ErrorField } from "../engine/rpc.gen";
import { listProblem } from "./listText";
import type { ListWindow } from "./listWindow";

const refused = (field?: ErrorField) => new EngineError({ code: -32602, message: "no", data: { kind: "invalid_params", ...(field === undefined ? {} : { field }) } });
const windowRefused = (error: EngineError): Pick<ListWindow, "lastFailure" | "params" | "total"> => ({ lastFailure: { kind: "refused", error }, params: null, total: undefined });
const banner = (field: ErrorField | undefined, sort: { key: "name"; direction: "ascending" } | null = null) => listProblem(windowRefused(refused(field)), sort).banner;

describe("a refused read of the list", () => {
  it("says what was refused by the field the engine names, not by the sort in force", () => {
    const byName = { key: "name", direction: "ascending" } as const;

    expect(banner("sort", byName)).toBe("Bitwire couldn't sort your downloads by Name: no.");
    expect(banner("states", byName)).toBe("Bitwire couldn't filter your downloads: no.");
    expect(banner("category")).toBe("Bitwire couldn't filter your downloads: no.");
    expect(banner("queue", byName)).toBe("Bitwire couldn't list this queue's downloads: no.");
    expect(banner(undefined, byName)).toBe("Bitwire couldn't list your downloads: no.");
  });
});
