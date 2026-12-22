import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineApi, type JobRefreshSourceParams } from "../engine/rpc.gen";
import { person, settleReads } from "../testing/user";
import { UpdateLink } from "./UpdateLink";

describe("the Update link sheet under an input method", () => {
  it("sends the link on an ordinary Enter and not on the Enter that ends a composition", async () => {
    const sent: JobRefreshSourceParams[] = [];
    const api = new EngineApi({ call: (_method, params) => Promise.resolve(void sent.push(params as JobRefreshSourceParams)) });
    render(() => <UpdateLink api={api} jobId="j1" onClose={() => undefined} />);
    const field = screen.getByLabelText("New link");
    await person().type(field, "https://files.example/new.iso");

    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    fireEvent.keyDown(field, { key: "Enter", keyCode: 229 });
    await settleReads();
    expect(sent).toEqual([]);

    await person().keyboard("{Enter}");
    await settleReads();
    expect(sent).toEqual([{ id: "j1", input: "https://files.example/new.iso" }]);
  });
});
