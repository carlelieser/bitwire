import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { isUnavailable, person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";
import { PROBE_DELAY_MS } from "./prober";

const FIRST = "https://files.example/first.iso";
const SECOND = "https://files.example/second.iso";
const PLAIN = "http://files.example/plain.iso";
const SECRET = "pa55-s3cret-w0rd";

async function open(links: string) {
  const { api, calls, transport } = await fakeApi("request-options");
  const added: JobView[][] = [];
  render(() => (
    <AddDialog api={api} transport={transport} isStandalone={false} initial={links} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={({ jobs }) => added.push(jobs)} chooseFolder={async () => null} />
  ));
  await settleReads();
  return { user: person(), calls, added };
}

const row = (index: number) => screen.getAllByRole("listitem")[index] as HTMLElement;
const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;
const advanced = () => screen.getByRole("button", { name: /Advanced/ });
const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
const sent = (calls: [string, unknown][], method: string) => calls.filter(([name]) => name === method).map(([, params]) => params);

async function show(user: ReturnType<typeof person>, index: number) {
  await user.click(row(index));
  await settleReads();
  if (advanced().getAttribute("aria-expanded") !== "true") {
    await user.click(advanced());
  }
}

async function signIn(user: ReturnType<typeof person>, index: number, name: string, password: string) {
  await show(user, index);
  await user.type(field("User name"), name);
  fireEvent.input(field("Password"), { target: { value: password } });
}

describe("the sign-in of each row in the add dialog", () => {
  it("sends a row's own sign-in with job.add, never with job.probe, and none for a row left empty", async () => {
    const { user, calls, added } = await open(`${FIRST}\n${SECOND}`);
    await signIn(user, 0, "ann", SECRET);
    await settleReads();

    await user.click(download());
    await settleReads();

    expect(sent(calls, "job.add")[0]).toMatchObject({
      inputs: [{ input: FIRST, key: expect.any(String), options: { credentials: { scheme: "password", userName: "ann", password: SECRET } } }, { input: SECOND, key: expect.any(String) }],
    });
    expect(JSON.stringify(sent(calls, "job.probe"))).not.toContain(SECRET);
    expect(added).toHaveLength(1);
  });

  it("leaves no typed secret in the page once the downloads are added", async () => {
    const { user } = await open(FIRST);
    await signIn(user, 0, "ann", SECRET);

    await user.click(download());
    await settleReads();

    const values = [...document.querySelectorAll("input")].map((input) => input.value).filter((value) => value !== "");
    expect(values.join()).not.toContain(SECRET);
    expect(document.body.innerHTML).not.toContain(SECRET);
  });

  it("sends a token for the token kind, chosen with the arrow keys, and masks it with a reveal button that names no value", async () => {
    const { user, calls } = await open(FIRST);
    await show(user, 0);
    await user.click(screen.getByRole("radio", { name: "User name and password" }));
    await user.keyboard("{ArrowRight}");

    const token = field("Token");
    expect(token.type).toBe("password");
    expect(token.autocomplete).toBe("new-password");
    fireEvent.input(token, { target: { value: SECRET } });
    await user.click(screen.getByRole("button", { name: "Show token" }));
    expect(token.type).toBe("text");
    expect(screen.getByRole("button", { name: "Hide token" })).toBeTruthy();
    expect(document.body.innerHTML).not.toContain(SECRET);

    await user.click(download());
    await settleReads();
    expect((sent(calls, "job.add")[0] as { inputs: unknown[] }).inputs).toEqual([{ input: FIRST, key: expect.any(String), options: { credentials: { scheme: "bearer", token: SECRET } } }]);
  });

  it("masks the password and keeps the browser from offering to save it", async () => {
    const { user } = await open(FIRST);
    await show(user, 0);

    expect(field("Password").type).toBe("password");
    expect(field("Password").autocomplete).toBe("new-password");
    expect(field("User name").autocomplete).toBe("off");
  });

  it("does not add on the Enter that ends an input method's composition in the password, and adds on the next Enter", async () => {
    const { user, calls } = await open(FIRST);
    await signIn(user, 0, "ann", SECRET);

    fireEvent.keyDown(field("Password"), { key: "Enter", isComposing: true });
    fireEvent.keyDown(field("Password"), { key: "Enter", keyCode: 229 });
    await settleReads();
    expect(sent(calls, "job.add")).toEqual([]);

    field("Password").focus();
    await user.keyboard("{Enter}");
    await settleReads();
    expect(sent(calls, "job.add")).toHaveLength(1);
  });
});

describe("Enter in the user name", () => {
  it("goes to the password while it is empty, and adds once the password is typed", async () => {
    const { user, calls } = await open(FIRST);
    await show(user, 0);

    await user.type(field("User name"), "ann");
    await user.keyboard("{Enter}");
    await settleReads();

    expect(sent(calls, "job.add")).toEqual([]);
    expect(document.activeElement).toBe(field("Password"));

    await user.type(field("Password"), "pw");
    await user.keyboard("{Enter}");
    await settleReads();
    expect(sent(calls, "job.add")).toHaveLength(1);
  });

  it("adds from the user name when the password is already typed", async () => {
    const { user, calls } = await open(FIRST);
    await signIn(user, 0, "ann", SECRET);

    field("User name").focus();
    await user.keyboard("{Enter}");
    await settleReads();

    expect(sent(calls, "job.add")).toHaveLength(1);
  });
});

describe("a refused sign-in", () => {
  it("shows under the password of the second row only, opens Advanced there, and goes once the password is edited", async () => {
    const { user, calls } = await open(`${FIRST}\n${SECOND}`);
    await signIn(user, 0, "ann", SECRET);
    await signIn(user, 1, "bob", "bad\u0001");
    await user.click(advanced());

    await user.click(download());
    await settleReads();

    const message = "This password can't be used: it can't hold a control character or be over 8 KiB.";
    expect(advanced().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText(message)).toBeTruthy();
    expect(field("Password").getAttribute("aria-invalid")).toBe("true");
    expect(field("Password").getAttribute("aria-describedby")).toBe(screen.getByText(message).id);
    expect(field("User name").getAttribute("aria-invalid")).toBe("false");
    expect(within(row(1)).getByText("Options refused")).toBeTruthy();
    expect(isUnavailable(download())).toBe(true);

    await user.click(row(0));
    await settleReads();
    expect(screen.queryByText(message)).toBeNull();

    await user.click(row(1));
    await settleReads();
    fireEvent.input(field("Password"), { target: { value: SECRET } });
    expect(screen.queryByText(message)).toBeNull();
    expect(isUnavailable(download())).toBe(false);
    await user.click(download());
    await settleReads();
    expect(sent(calls, "job.add")).toHaveLength(2);
  });

  it("shows a refused user name under the user name", async () => {
    const { user } = await open(FIRST);
    await signIn(user, 0, "an:n", SECRET);

    await user.click(download());
    await settleReads();

    expect(field("User name").getAttribute("aria-invalid")).toBe("true");
    expect(field("Password").getAttribute("aria-invalid")).toBe("false");
    expect(screen.getByText(/This user name can't be used/)).toBeTruthy();
  });
});

describe("a link that is not encrypted", () => {
  it("warns, is refused without the box ticked, and is added with it", async () => {
    const { user, calls } = await open(PLAIN);
    await signIn(user, 0, "ann", SECRET);
    expect(screen.getByText(/This link uses http, so anyone on the network could read the sign-in/)).toBeTruthy();

    await user.click(download());
    await settleReads();
    expect(screen.getByText("This sign-in can't go to an http link unless you choose Allow sending it unencrypted. Choose it, or use an https link.")).toBeTruthy();
    expect(isUnavailable(download())).toBe(true);

    await user.click(screen.getByRole("checkbox", { name: "Allow sending it unencrypted" }));
    expect(screen.queryByText(/can't go to an http link/)).toBeNull();
    await user.click(download());
    await settleReads();

    const second = sent(calls, "job.add")[1] as { inputs: { options: { credentials: object } }[] };
    expect(second.inputs[0]?.options.credentials).toEqual({ scheme: "password", userName: "ann", password: SECRET, allowUnencrypted: true });
  });

  it("offers no such box for an https link", async () => {
    const { user } = await open(FIRST);
    await show(user, 0);

    expect(screen.queryByRole("checkbox", { name: "Allow sending it unencrypted" })).toBeNull();
    expect(screen.queryByText(/This link uses http/)).toBeNull();
  });
});

describe("a link that holds a user name and password", () => {
  const WITH_LOGIN = `https://ann:${SECRET}@files.example/`;

  it("says the login is used and kept out of the link, and shows the link without it", async () => {
    const { user, added } = await open(WITH_LOGIN);
    await show(user, 0);

    expect(screen.getByText(/This link holds a user name and password/)).toBeTruthy();
    expect(row(0).querySelector(".add-entry-name")?.getAttribute("title")).toBe("https://files.example/");
    expect(screen.getByLabelText("Add https://files.example/")).toBeTruthy();
    const shown = [...document.querySelectorAll("input")].filter((input) => input.type !== "checkbox").map((input) => input.value);
    expect(shown.join()).not.toContain(SECRET);
    expect(document.body.innerHTML).not.toContain(SECRET);

    await user.click(download());
    await settleReads();
    expect(added[0]?.[0]?.input).toBe("https://files.example/");
  });

  it("refuses a user name with a colon under the sign-in, before the row is added", async () => {
    const { user } = await open("https://ann%3Ax:pw@files.example/a.iso");
    await settleReads();
    await show(user, 0);

    expect(screen.getByText("The user name or password in this link can't be used. Take them out of the link and type them under Sign-in.")).toBeTruthy();
    expect(within(row(0)).getByText("Options refused")).toBeTruthy();
    expect(isUnavailable(download())).toBe(true);
  });
});

describe("a secret shown in one row", () => {
  it("is masked again in the next row, for a password and for cookies", async () => {
    const { user } = await open(`${FIRST}\n${SECOND}`);
    await show(user, 0);
    await user.click(screen.getByRole("button", { name: "Show password" }));
    await user.click(screen.getByRole("button", { name: "Show cookies" }));
    expect([field("Password").type, field("Cookies").type]).toEqual(["text", "text"]);

    await show(user, 1);

    expect([field("Password").type, field("Cookies").type]).toEqual(["password", "password"]);
    expect(screen.getByRole("button", { name: "Show password" }).getAttribute("aria-pressed")).toBe("false");
  });

  it("is masked again when the only row becomes another link", async () => {
    const { user } = await open(FIRST);
    await show(user, 0);
    await user.click(screen.getByRole("button", { name: "Show password" }));

    const links = screen.getByLabelText("Links");
    await user.clear(links);
    await user.type(links, SECOND);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);

    expect(field("Password").type).toBe("password");
  });
});

describe("what the sign-in fields name as their description", () => {
  it("ties the http warning to the fields and the box, and the link note to the fields", async () => {
    const { user } = await open(`http://ann:${SECRET}@files.example/a.iso`);
    await show(user, 0);
    await user.type(field("User name"), "bob");

    const warning = screen.getByText(/This link uses http, so anyone on the network could read the sign-in/);
    const note = screen.getByText(/Bitwire signs in with them unless you type a sign-in here/);
    for (const label of ["User name", "Password"]) {
      expect(field(label).getAttribute("aria-describedby")?.split(" ")).toEqual([warning.id, note.id]);
    }
    expect(screen.getByRole("checkbox", { name: "Allow sending it unencrypted" }).getAttribute("aria-describedby")).toBe(warning.id);
  });

  it("adds a refusal to the one field it concerns, ahead of the others", async () => {
    const { user } = await open(`${FIRST}`);
    await signIn(user, 0, "ann", "bad\u0001");
    await user.click(download());
    await settleReads();

    const message = screen.getByText(/This password can't be used/);
    expect(field("Password").getAttribute("aria-describedby")).toBe(message.id);
    expect(field("User name").getAttribute("aria-describedby")).toBeNull();
  });

  it("is a group named Sign-in that holds the kind, the fields, and the box", async () => {
    const { user } = await open(PLAIN);
    await show(user, 0);

    const group = screen.getByRole("group", { name: "Sign-in" });
    expect(within(group).getByRole("radio", { name: "User name and password" })).toBeTruthy();
    expect(within(group).getByLabelText("Password")).toBeTruthy();
    expect(within(group).getByRole("checkbox", { name: "Allow sending it unencrypted" })).toBeTruthy();
  });
});
