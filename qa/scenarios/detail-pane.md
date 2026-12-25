# Detail pane: one download's details

Fields follow [TEMPLATE.md](TEMPLATE.md). Added 2026-12-25 by QA A. The exact
documentation each check is judged by is quoted in the scenario's code
(`harness/src/scenarios/detailSpecs.ts`) and printed in every run report.

## QA-DET-01: One download's detail pane, while it downloads and once it completes

- Journey: a person selects a download to see how it is going and what it is, then looks at one that finished.
- Criticality: C2.
- Tier: MVP.
- Platforms: macOS, Windows, Linux (run on Linux; macOS and Windows are parked, A-160 and A-144).
- Network: host-only.
- Documentation:
  - D1 `docs/FEATURES.md` §5 "Detail pane", its property table (Position, Width, Focus, Header, Tabs).
  - D2 the same section, **Overview** items 2 (Progress), 3 (Segment map) and 5 (Details), and its Accept line on the segment map's label.
  - D3 the same section, **Connections**, **Integrity**, **Log** (the entry kinds `added`, `started`, `downloading`, `completed`) and **Request**.
  - D4 the same section, **Messages**: "Copy (URL, checksum, log) | Toast | \"Copied {what}\"".
  - D5 `docs/TODO.md` "Detail pane": "Sources tab | Source data in the API | Unscheduled".
- Preconditions: VM snapshot `qa-base`; a fresh profile, welcome flow skipped by the harness.
- Fixtures: FX-SMALL; FX-LARGE, under a global cap of 1 MB/s (`bitwire limit 1M`) so that it is still downloading through every step. The cap is global, so the job has no speed limit of its own.
- Steps:
  1. Add FX-SMALL through the add dialog. Wait: it is complete, bound 30 s.
     - Check 1.1 [D1]: with no row selected, no pane is shown. If a row is selected after the add, this is UNCLEAR.
  2. Set the cap, add FX-LARGE, and wait until it is past 5 %, bound 30 s. Click its row. Wait: the pane is shown, bound 5 s.
     - Check 1.2 [D1]: the pane is right of the list, headed by `large.bin`, a state line, the row action button and **More actions**.
     - Check 1.3 [D1]: the pane is 360 px wide.
     - Check 1.4 [D1, D5]: the tabs are Overview, Connections, Integrity, Log and Request in that order, and Overview is selected.
     - Check 1.5 [D1, D5]: a Sources tab (NOT BUILT while the TODO line stands).
  3. Read the Overview.
     - Check 2.1 [D2]: "{done} of {size} · {n}%", a speed with the time left, and "Elapsed {time}".
     - Check 2.2 [D2]: the `role="img"` segment map's label gives the same complete, in-progress and failed counts as the cells it draws.
     - Check 2.3 [D2]: the rows are Folder (with **Reveal**), URL (with **Copy**), Queue, Category, Added, Type and Resumable "Yes", in that order.
  4. Press the URL row's **Copy**. Wait: a toast, bound 5 s.
     - Check 2.4 [D4]: the toast reads "Copied URL".
  5. Click large.bin's row, then press real `Enter`, then real `Esc`. Wait: each for its focus, bound 2 s.
     - Check 3.2 [D1]: after `Enter` the focus is inside the pane; after `Esc` it is on large.bin's row.
  6. Choose **Connections**. Wait: a summary and a Downloading row, bound 5 s.
     - Check 3.1 [D3]: a summary "{n} of {m} connections", with " · this host allows {k}" when the engine reports it, and one table row per connection. At least one row is Downloading, and every status is Connecting, Downloading, Stalled or Retrying.
  7. Choose **Integrity**, then **Log**. Wait: each tab's content, bound 5 s.
     - Check 4.1 [D3]: "No checksum to verify against. Add one to confirm the file is intact." and **Add checksum…**.
     - Check 4.2 [D3]: the entries "Added", "Started" and "Downloading {size}, resumable", each with an HH:MM:SS time.
  8. Choose **Request**. Wait: its rows, bound 5 s.
     - Check 4.3 [D3]: Link is the fixture URL, followed by Method "GET". User agent reads "Bitwire's own"; Referrer, Headers, Cookies and Speed limit read "None"; Connections reads "Default". **Copy request** and **Edit…** are offered.
  9. Click small.bin's row. Wait: the pane names it, bound 5 s. Then choose Overview, Connections and Log in turn.
     - Check 5.1 [D1]: Request is still the selected tab.
     - Check 5.2 [D2, D3]: "Took {time} · {speed} average", a Completed row, "No open connections. Connections open while the download is active.", and a "Completed" log entry.
- Goal: the selected job's pane shows its name and state (1.2), its progress while it downloads (2.1), and what a finished job took (5.2).
- Teardown: revert the VM to `qa-base`.
- Not built: Check 1.5 (D5). Not covered here: the pane's resizing and whether its width persists; the problem alerts and the sign-in sheet; the Log tab's level toggles, **Copy log** and following; the Request tab's **Last response**; the many-jobs pane (QA-LSU-02 2.2 covers it).
