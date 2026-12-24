# Pausing, resuming, retrying, and surviving interruptions

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Preconditions as in
[add.md](add.md); Teardown: revert the VM to `qa-base`. "Bytes fetched
again" is read from the fixture server's request log: the sum of bytes sent
for the file minus its size.

## QA-CTL-01: Pause and resume a download

- Journey: pause a download and later resume it without starting over.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-3.2: "| Pause / resume    | Any non-terminal job; resume re-queues it"
  - D2 `FEATURES.md` §F-5.1: "Keyboard: `⌘/Ctrl+N` add, `Space` pause/resume"
  - D3 `FEATURES.md` §F-2.2: "Resumes across pause, app restart, crash, sleep/wake, network change."
- Fixtures: FX-LARGE.
- Steps:
  1. Add FX-LARGE — wait: progress above 10 %, bound 20 s.
  2. Select the row, press `Space` — wait: state Paused, bound 2 s.
     - Check 2.1 [D1, D2]: the job is listed under Paused; the server log shows no new request for the file between the Paused state and step 3, and every response open at the pause ended.
  3. Press `Space` again — wait: Completed, bound 120 s.
     - Check 3.1 [D3]: every request after the resume carries a `Range` starting past byte 0; bytes fetched again ≤ 16 MB (one piece per connection).
     - Check 3.2: the file's SHA-256 is the fixture's.
- Goal: the file completes correct without a restart from zero.
- Keyboard-alone variant: as written (already keyboard).

## QA-RES-01: Quit the app mid-download and start it again

- Journey: quit Bitwire during a download and find it continuing after restart.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-2.2: "Resumes across pause, app restart, crash, sleep/wake, network change."
  - D2 `FEATURES.md` §F-5.1 Engine connection: "Downloads resume from their last checkpoint."
  - D3 `FEATURES.md` §F-5.1 Tray and menu bar, Lifecycle: "| **Stop downloads and quit** | `engine.pauseAll`, engine stop, UI exit; listed only while jobs are active |"
- Fixtures: FX-LARGE.
- Steps:
  1. Add FX-LARGE — wait: progress above 20 %, bound 30 s.
  2. Open the tray menu (right-click the icon; menu bar on macOS) and choose **Stop downloads and quit** — wait: no app and no `bitwired` process in the guest, bound 15 s.
     - Check 2.1 [D3]: the menu lists **Stop downloads and quit**; no file at the final path; the part file exists.
  3. Start the app — wait: the job listed Paused, bound 10 s; select it and press `Space` — wait: Completed, bound 180 s.
     - Check 3.1 [D1, D2, D3]: the job is listed Paused after the restart (D3 paused it) and completes after `Space`; every request after it starts past byte 0; bytes fetched again ≤ 16 MB per connection.
     - Check 3.2: the file's SHA-256 is the fixture's.
- Goal: a correct file with progress kept across the restart.
- Keyboard-alone variant: the menu bar by keyboard on macOS; the tray menu has no keyboard path on Windows and Linux, noted as pointer-only.
- Note: **Quit Bitwire** keeps the engine running until its jobs finish (D3's table, "the engine finishes active and scheduled jobs"), so it is not an engine restart; this scenario uses **Stop downloads and quit**, which stops the engine.
- Harness note (Linux): when GNOME's indicator does not open the menu for the harness's pointer, the harness records the right-click's frame and the menu's items as the app publishes them (`com.canonical.dbusmenu`), then activates the item with the message the shell sends for a click; the report says so.

## QA-RES-02: The engine dies mid-download

- Journey: the engine crashes and the person does nothing; the download carries on.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Engine connection: "| Engine stopped mid-session      | Banner: \"Engine stopped. Reconnecting…\" with **Restart engine**; job list keeps its last data, dimmed; job actions disabled | Restart after 1 s, 2 s, 4 s"
  - D2 same section, Accept: "killing the engine mid-download shows the banner within 1 s and the download resumes after reconnecting with no user action."
- Fixtures: FX-LARGE.
- Steps:
  1. Add FX-LARGE — wait: progress above 20 %, bound 30 s.
  2. Kill the `bitwired` process in the guest (SIGKILL; `TerminateProcess` on Windows), by its pid read from the guest — wait: banner visible, bound 1 s.
     - Check 2.1 [D1, D2]: banner text exactly "Engine stopped. Reconnecting…" with **Restart engine**; the list is dimmed; job actions are disabled.
  3. Do nothing — wait: Completed, bound 180 s.
     - Check 3.1 [D2]: the banner clears and the job completes with no input; bytes fetched again ≤ 16 MB per connection.
     - Check 3.2: the file's SHA-256 is the fixture's.
- Goal: the download completes correct with no user action.
- Keyboard-alone variant: none needed (no input); listed as N/A.

## QA-RTY-01: A failed download is retried by the person

- Journey: a download fails on a server error; the person presses Retry and it finishes.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-2.3: "A job that has failed stays `Failed` until a person's action retries it"
  - D2 `FEATURES.md` §F-3.2: "| Retry             | Re-queues a `Failed` job, keeping verified progress"
  - D3 `FEATURES.md` §F-2.3: "Exponential backoff with full jitter, base 1 s, cap 5 min, default 10 attempts per source."
- Fixtures: FX-500 (once 30 % of the file is sent, the responses under way are cut and every request answers `500` until switched off).
- Preconditions add: in Settings, **Retries per source** set to 2 (setting key `retry.max_attempts`, FEATURES §F-5.1 Settings), so the failure comes in bounded time; the value is read back with `settings.get` into the evidence.
- Steps:
  1. Add FX-500 — wait: state Failed, bound 120 s.
     - Check 1.1 [D3]: the server log shows exactly 3 requests for the failing source before the failure (the try cut at the switch and 2 retries; P-22), the gaps growing as the backoff says (base 1 s, full jitter: each gap ≤ its cap, plus 0.5 s for the request's way). When the switch cut several parallel connections and the count differs, the check is UNCLEAR: D3 counts attempts per source, not per connection.
     - Check 1.2 [D1]: no request for the file arrives between the Failed state and the Retry in step 2.
  2. Switch FX-500 off; choose **Retry** on the row — wait: Completed, bound 120 s.
     - Check 2.1 [D2]: requests after Retry start past the bytes completed before the failure; bytes fetched again ≤ 16 MB per connection.
     - Check 2.2: the file's SHA-256 is the fixture's.
- Goal: Retry finishes the file with progress kept.
- Keyboard-alone variant: select the row, open its context menu with `Shift+F10`, choose **Retry**.

## QA-RTY-02: A busy server asks Bitwire to wait

- Journey: a server replies "busy, come back in 30 s"; Bitwire waits and then finishes.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-2.3: "A job held back by a host's quiet period before its probe shows as `Waiting` with `retryAt` set to when the period ends (\"Waiting · retry in 30 s\")"
  - D2 `FEATURES.md` §F-2.3 Accept: "a `Retry-After: 30` reply produces no request to that host for 30 s"
- Fixtures: FX-503 (armed after the add dialog's probe, so the `503` answers the job's own request; the dialog's probe failing is QA-ADD-02's case).
- Steps:
  1. Type the FX-503 URL in the add dialog — wait: the row probed, bound 5 s; the harness arms FX-503; press **Download** — wait: state Waiting, bound 10 s.
     - Check 1.1 [D1]: the row's state line reads "Waiting · retry in" followed by a whole number of seconds ≤ 30.
  2. Wait: Completed, bound 90 s.
     - Check 2.1 [D2]: in the server log, the first request after the `503` is ≥ 30 s after it (server clock).
     - Check 2.2: the file's SHA-256 is the fixture's.
- Goal: the file completes and the host was left alone for the period.

## QA-NET-01: The network drops for a minute

- Journey: the network goes away during a download and comes back; nothing is lost.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-2.3: "Offline, the failure uses no attempt of the job or of a connection, and the job shows as `Waiting` with no retry time until the network is back."
  - D2 `FEATURES.md` §F-2.3 Accept: "a 60 s network outage consumes zero attempts."
- Fixtures: FX-LARGE.
- Steps:
  1. Add FX-LARGE — wait: progress above 20 %, bound 30 s.
  2. Take the guest's network link down at the hypervisor (QEMU `set_link off`) — wait: state Waiting, bound 60 s.
     - Check 2.1 [D1]: the state line is "Waiting" with no retry time.
  3. Keep the link down for 60 s by the host clock, then `set_link on` — wait: Completed, bound 180 s.
     - Check 3.1 [D2]: the engine log shows no attempt counted during the outage; the job did not fail.
     - Check 3.2: the file's SHA-256 is the fixture's.
- Goal: the file completes correct with no failure.
- Note: the 60 s outage is the documented condition itself, not a wait for the app; the app's checks still wait on events.
- Note: `TODO.md` "Not verified yet" lists `OsNetEnv` with the network really off; this scenario is that check, and a FAIL here is a FAIL.
