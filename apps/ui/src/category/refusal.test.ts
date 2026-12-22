import { describe, expect, it } from "vitest";

import { addRefusal } from "../add/addRefusal";
import { checking } from "../add/model";
import { AddFailure } from "../add/submit";
import { EngineError } from "../engine/errors";
import { categoryPlace, CATEGORY_REFUSED } from "./refusal";

const refusedAt = (path: string) => new EngineError({ code: 1104, message: "no such category", data: { kind: "invalid_input", field: "category", path } });

describe("categoryPlace", () => {
  it("names the entry a category was refused in, and none for the shared one or an update's", () => {
    expect(categoryPlace(refusedAt("inputs[2].category"))).toEqual({ entry: 2 });
    expect(categoryPlace(refusedAt("options.category"))).toEqual({});
    expect(categoryPlace(refusedAt("category"))).toEqual({});
  });

  it("is none for a refusal of anything else", () => {
    const header = new EngineError({ code: 1104, message: "bad", data: { kind: "invalid_input", field: "headers", path: "inputs[0].options.headers[0].name" } });

    expect(categoryPlace(header)).toBeUndefined();
    expect(categoryPlace(new Error("boom"))).toBeUndefined();
  });
});

describe("addRefusal for a category", () => {
  const rows = [checking("https://a.example/a.iso"), checking("https://a.example/b.iso")];

  it("goes to the row the path names, by its place among the rows sent", () => {
    const refusal = addRefusal(new AddFailure(refusedAt("inputs[1].category"), rows));

    expect(refusal).toEqual({ category: { input: "https://a.example/b.iso" } });
  });

  it("goes to the alert when it names no row", () => {
    expect(addRefusal(new AddFailure(refusedAt("options.category"), rows))).toEqual({ alert: CATEGORY_REFUSED });
  });
});
