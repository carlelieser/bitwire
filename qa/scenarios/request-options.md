# Request options: a download's own header, cookie, user agent, referrer and sign-in

Fields follow [TEMPLATE.md](TEMPLATE.md). Added 2026-12-25 by QA A. The exact
documentation each check is judged by is quoted in the scenario's code
(`harness/src/scenarios/requestOptions.ts`) and printed in every run report.
The fixture server logs every request's headers (`fixture-requests.jsonl`);
the values typed are test values, and the password is masked in reports.

The guest logs in automatically, which leaves GNOME's Secret Service with no
unlocked login keyring; the app then refuses to keep a job's secrets ("Bitwire
couldn't reach the system keychain…"), as it should. Every run therefore makes
and unlocks the login keyring with the guest's login password
(`harness/guest/keyring.py`), as a password login does, and proves it takes a
write before the app starts.

## QA-REQ-01: A download's own header, cookie, user agent and referrer reach the server

- Journey: a person adds a download that needs a header, a cookie, a user agent and a referrer of its own, and checks what Bitwire keeps of them.
- Criticality: C2.
- Tier: MVP.
- Platforms: macOS, Windows, Linux (run on Linux; macOS and Windows are parked, A-160 and A-144).
- Network: host-only.
- Documentation:
  - D1 `docs/FEATURES.md` §F-2.6 Custom request options, its Accept line.
  - D2 `docs/FEATURES.md` §5 Add dialog, Advanced (Headers, Cookies, User agent, Referrer).
  - D3 `docs/ARCHITECTURE.md` §7.2, the referrer sent as `strict-origin-when-cross-origin`.
  - D4 `docs/FEATURES.md` §5 Detail pane, Request, and its Accept line.
- Preconditions: VM snapshot `qa-base`; a fresh profile, welcome flow skipped by the harness; the login keyring unlocked (above).
- Fixtures: FX-SMALL.
- Steps (keys are real):
  1. Open the add dialog with FX-SMALL's link; open Advanced; **Add header**, name `X-QA-Probe`, value `hdr-7c1`; Cookies `qa=ck91`; User agent `QA-Agent/1.0`; Referrer `http://ref.qa.test/page?x=1`. Wait: the dialog steady, bound 10 s. **Download**. Wait: the dialog closes, bound 10 s; the download complete, bound 30 s.
     - Check 1.1 [D1, D2]: every request for the file (the probe's single byte aside) carries `X-QA-Probe: hdr-7c1`.
     - Check 1.2 [D1, D2]: every one carries `Cookie: qa=ck91`.
     - Check 1.3 [D1, D2]: every one carries `User-Agent: QA-Agent/1.0`.
     - Check 1.4 [D1, D3]: every one carries `Referer: http://ref.qa.test/` (the fixture server is another origin, so only the referrer's origin).
  2. Select the row; the detail pane's **Request** tab.
     - Check 2.1 [D4]: Headers reads "1 header saved: X-QA-Probe. Its value is not shown."; User agent `QA-Agent/1.0`; the referrer's site; neither `hdr-7c1` nor `ck91` anywhere in the tab.
     - Check 2.2 [D1]: neither value in plain text under the user's data, config and cache folders, the app's output, or the user journal (S1).

## QA-REQ-02: A download behind a Basic sign-in, signed in from the add dialog

- Journey: a person adds a link that asks for a sign-in, types it in the add dialog, allows it over `http`, and downloads the file.
- Criticality: C2.
- Tier: MVP.
- Platforms: macOS, Windows, Linux (run on Linux; macOS and Windows are parked).
- Network: host-only.
- Documentation:
  - D1 `docs/FEATURES.md` §F-2.6, HTTP auth, Sign-in ("sent only once the server answers `401` with a challenge, never before"), and its Accept line.
  - D2 `docs/FEATURES.md` §5 Add dialog, messages table, Sign-in required.
  - D3 `docs/FEATURES.md` §5 Add dialog, Advanced, Sign-in and **Allow sending it unencrypted**.
- Preconditions: as QA-REQ-01.
- Fixtures: FX-AUTH (`401` with `WWW-Authenticate: Basic realm="QA files"` until its test sign-in is sent).
- Steps:
  1. Open the add dialog with FX-AUTH's link. Wait: "Sign-in required", bound 10 s.
     - Check 1.1 [D2]: the row reads "Sign-in required", the Sign-in fields show, and the row is unchecked.
     - Check 1.2 [D2]: the row's second line reads "401 Unauthorized" (S3).
     - Then type User name and Password, in the form's order; click **Allow sending it unencrypted**; **Sign in** if it is still shown. Wait: the row checked, bound 10 s.
     - Check 1.3 [D2, D3]: the row is checked and no longer reads Sign-in required.
  2. **Download**. Wait: complete, bound 30 s.
     - Check 2.1 [D1]: the file's SHA-256 is FX-AUTH's (S1).
     - Check 2.2 [D1]: the first request carries no `Authorization`, and every one that does comes after a `401`.
     - Check 2.3 [D1 Accept]: the password in plain text nowhere under the user's data, config and cache folders, the app's output, or the user journal (S1).

## Runs

- QA-REQ-01: [T0712](../reports/2026-12-25T0712-linux-8ebf371d.md) on main 8ebf371d, PASS 6/6.
- QA-REQ-02: [T0714](../reports/2026-12-25T0714-linux-8ebf371d.md) on main 8ebf371d, FAIL 2/6: 1.2 "sign-in needed" (#494); 1.3 the refusal stays after the box is ticked (#493), so 2.1 and 2.2 fail with it.
