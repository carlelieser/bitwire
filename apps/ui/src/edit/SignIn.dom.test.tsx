import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { NO_OPTIONS, PLAIN_HTTP, SIGNED_IN, SIGNED_IN_HTTP, WITH_TOKEN } from "../preview/requestJobs";
import { fakeApi } from "../request/fakeApi";
import { person, settle, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

const SECRET = "pa55-s3cret-w0rd";

async function open(name: string) {
  const user = person();
  const { api, calls } = await fakeApi("request-options");
  const job = (await api.jobList()).jobs.find((entry) => entry.name === name) as JobView;
  const closed: boolean[] = [];
  render(() => <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => closed.push(true)} />);
  await settleReads();
  await user.click(screen.getByRole("button", { name: /Advanced/ }));
  settle();
  return { user, calls, api, job, closed };
}

const updates = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.update").map(([, params]) => params);
const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
const save = () => screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
const press = (name: string) => within(screen.getByRole("group", { name: "Sign-in" })).getByRole("button", { name });
const advanced = () => screen.getByRole("button", { name: /Advanced/ });

async function replace(user: ReturnType<typeof person>) {
  press("Replace…").focus();
  await user.keyboard("{Enter}");
  settle();
}

describe("Enter in the user name", () => {
  it("goes to the password while it is empty, and saves once the password is typed", async () => {
    const { user, calls, closed } = await open(NO_OPTIONS);

    await user.type(field("User name"), "ann");
    await user.keyboard("{Enter}");
    await settleReads();

    expect(updates(calls)).toEqual([]);
    expect(closed).toEqual([]);
    expect(document.activeElement).toBe(field("Password"));

    await user.type(field("Password"), "pw");
    await user.keyboard("{Enter}");
    await settleReads();
    expect(updates(calls)).toHaveLength(1);
    expect(closed).toEqual([true]);
  });
});

describe("a job that has a sign-in", () => {
  it("reads Saved in both fields, which cannot be typed in, with no user name and no value", async () => {
    await open(SIGNED_IN);

    for (const label of ["User name", "Password"]) {
      const saved = field(label);
      expect([saved.value, saved.disabled, saved.type]).toEqual(["Saved", true, "text"]);
    }
    expect(press("Replace…")).toBeTruthy();
    expect(press("Remove")).toBeTruthy();
  });

  it("sends nothing for the sign-in while it is untouched, whatever else is saved", async () => {
    const { user, calls } = await open(SIGNED_IN);

    await user.type(screen.getByLabelText("User agent"), "Agent/1");
    await user.click(save());
    await settleReads();

    expect(updates(calls)).toHaveLength(1);
    expect(updates(calls)[0]).not.toHaveProperty("credentials");
  });

  it("replaces it with what is typed, starting in its kind with focus in the first field, and keeps no secret in the page after Save", async () => {
    const { user, calls, job, closed } = await open(WITH_TOKEN);
    expect(field("Token").value).toBe("Saved");
    await replace(user);

    expect(document.activeElement).toBe(field("Token"));
    expect(field("Token").value).toBe("");
    fireEvent.input(field("Token"), { target: { value: SECRET } });
    expect(document.body.innerHTML).not.toContain(SECRET);
    await user.click(save());
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, credentials: { scheme: "bearer", token: SECRET } }]);
    expect(closed).toEqual([true]);
    expect([...document.querySelectorAll("input")].map((input) => input.value).join()).not.toContain(SECRET);
  });

  it("goes back to the saved one with Keep saved, and sends nothing", async () => {
    const { user } = await open(SIGNED_IN);
    await replace(user);
    await user.type(field("User name"), "ann");
    expect(save().disabled).toBe(false);

    await user.click(press("Keep saved"));
    settle();

    expect(field("User name").value).toBe("Saved");
    expect(document.activeElement).toBe(press("Replace…"));
    expect(save().disabled).toBe(true);
  });

  it("removes it on Save with null, which Keep takes back before then", async () => {
    const { user, calls, job } = await open(SIGNED_IN);

    press("Remove").focus();
    await user.keyboard("{Enter}");
    settle();
    expect(screen.getByText("Sign-in will be removed when you save.")).toBeTruthy();
    expect(document.activeElement).toBe(press("Keep"));
    await user.keyboard("{Enter}");
    settle();
    expect(save().disabled).toBe(true);

    press("Remove").focus();
    await user.keyboard("{Enter}");
    settle();
    await user.click(save());
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, credentials: null }]);
  });

  it("starts a replacement for a sign-in allowed over http with the box ticked", async () => {
    const { user } = await open(SIGNED_IN_HTTP);
    expect(screen.getByText("It may be sent over an unencrypted link.")).toBeTruthy();

    await replace(user);

    expect((screen.getByRole("checkbox", { name: "Allow sending it unencrypted" }) as HTMLInputElement).checked).toBe(true);
  });
});

describe("a job that has none", () => {
  it("shows the fields, and sends nothing until something is typed", async () => {
    const { user, calls } = await open(NO_OPTIONS);
    expect(save().disabled).toBe(true);

    await user.type(field("User name"), "ann");
    fireEvent.input(field("Password"), { target: { value: SECRET } });
    await user.click(save());
    await settleReads();

    expect(updates(calls)).toMatchObject([{ credentials: { scheme: "password", userName: "ann", password: SECRET } }]);
  });

  it("saves on Enter in the password, but not on the Enter that ends an input method's composition", async () => {
    const { user, calls } = await open(NO_OPTIONS);
    await user.type(field("User name"), "ann");
    fireEvent.input(field("Password"), { target: { value: SECRET } });

    fireEvent.keyDown(field("Password"), { key: "Enter", isComposing: true });
    fireEvent.keyDown(field("Password"), { key: "Enter", keyCode: 229 });
    await settleReads();
    expect(updates(calls)).toEqual([]);

    field("Password").focus();
    await user.keyboard("{Enter}");
    await settleReads();
    expect(updates(calls)).toHaveLength(1);
  });
});

describe("a refused sign-in", () => {
  it("shows under the token and nowhere else, opens Advanced, blocks Save, and goes when the token is edited", async () => {
    const { user } = await open(WITH_TOKEN);
    await replace(user);
    fireEvent.input(field("Token"), { target: { value: "a b" } });
    await user.click(advanced());

    await user.click(save());
    await settleReads();

    const message = "This token can't be used: letters, digits, and -._~+/, then any = signs, at most 8 KiB.";
    expect(advanced().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText(message)).toBeTruthy();
    expect(field("Token").getAttribute("aria-invalid")).toBe("true");
    expect(field("Token").getAttribute("aria-describedby")).toBe(screen.getByText(message).id);
    expect(save().disabled).toBe(true);

    fireEvent.input(field("Token"), { target: { value: "abc" } });
    expect(screen.queryByText(message)).toBeNull();
    expect(save().disabled).toBe(false);
  });

  it("refuses a sign-in for an http link until the box is ticked, then saves it allowed", async () => {
    const { user, calls, job } = await open(PLAIN_HTTP);
    expect(screen.getByText(/This link uses http, so anyone on the network could read the sign-in/)).toBeTruthy();
    await user.type(field("User name"), "ann");
    fireEvent.input(field("Password"), { target: { value: SECRET } });

    await user.click(save());
    await settleReads();
    expect(screen.getByText("This sign-in can't go to an http link unless you choose Allow sending it unencrypted. Choose it, or use an https link.")).toBeTruthy();
    expect(save().disabled).toBe(true);

    await user.click(screen.getByRole("checkbox", { name: "Allow sending it unencrypted" }));
    await user.click(save());
    await settleReads();

    expect(updates(calls).at(-1)).toEqual({ id: job.id, credentials: { scheme: "password", userName: "ann", password: SECRET, allowUnencrypted: true } });
  });
});
