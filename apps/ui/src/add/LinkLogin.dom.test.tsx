import { render, screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

beforeEach(() => localStorage.clear());

const SECRET = "pa55-s3cret-w0rd";
const PLAIN_WITH_LOGIN = `http://ann:${SECRET}@files.example/plain.iso`;

async function open(links: string, findJob: () => undefined = () => undefined) {
  const { api, calls, transport } = await fakeApi("request-options");
  render(() => <AddDialog api={api} transport={transport} isStandalone={false} initial={links} findJob={findJob} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />);
  await settleReads();
  const user = person();
  await user.click(screen.getByRole("button", { name: /Advanced/ }));
  return { user, calls };
}

const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
const box = () => screen.queryByRole("checkbox", { name: "Allow sending it unencrypted" });

describe("an http link that holds its own login", () => {
  it("says the login is sent unencrypted, offers no box that would not decide it, and does not say it is sent only if allowed", async () => {
    await open(PLAIN_WITH_LOGIN);

    expect(screen.getByText(/uses http, so Bitwire will send them unencrypted/)).toBeTruthy();
    expect(screen.queryByText(/It is sent only if you choose Allow sending it unencrypted/)).toBeNull();
    expect(box()).toBeNull();
    expect(document.body.innerHTML).not.toContain(SECRET);
  });

  it("hands the choice to the box once a sign-in is typed, which replaces the login", async () => {
    const { user } = await open(PLAIN_WITH_LOGIN);

    await user.type(field("User name"), "bob");

    expect(box()).toBeTruthy();
    expect(screen.getByText(/It is sent only if you choose Allow sending it unencrypted/)).toBeTruthy();
    expect(screen.queryByText(/uses http, so Bitwire will send them unencrypted/)).toBeNull();
    expect(screen.getByText(/Bitwire signs in with them unless you type a sign-in here/)).toBeTruthy();
  });
});
