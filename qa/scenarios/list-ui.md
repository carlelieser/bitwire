# The download list's UI step (QA B)

Platforms macOS, Windows, Linux; Network host-only; Criticality C2; Tier MVP.
Scenarios for the list as it moves onto the engine-held view (Lead B's series:
#242 counts, then the palette's Downloads group and the list itself). Each is
written when its PR is on `main`.

## QA-LSU-01: The sidebar's numbers follow the engine

- Journey: add downloads, remove them all, live through an engine restart, and read true numbers in the sidebar each time.
- Added 2026-12-24 with #242 (main ca1d9324), which reads the counts from the engine (`job.counts`).
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Sidebar, **Counts**: "the numbers are the engine's, from one `job.counts` read (ARCHITECTURE §9.2) that gives every count at once: **All** is every job, history included; a state's is the jobs in the engine states of its group (the table above), so each job counts once in a state; a queue's and a category's are the jobs in it, a queue or category with none showing 0."
  - D2 same: "They are read when the window opens, and again after the events that change one (ARCHITECTURE §9.4): `job.added` and `job.removed`; … and `events.resync` and the engine's return. The read waits until those events pause for 150 ms, and at the latest 1 s after the first of them"
  - D3 `FEATURES.md` §F-5.1 Job list, Header: "View title | Left | Sidebar item name and job count in secondary text: "All · 1,284""
  - D4 `FEATURES.md` §F-5.1 Selection and keyboard: "`⌘/Ctrl`+click, `Shift`+click, `⌘/Ctrl+A` | Toggle, range, select all"
  - D5 `FEATURES.md` §F-5.1 Confirmation dialogs, Remove (finished): "Remove {n} downloads from the list?"; **Keep** / **Remove**
- Fixtures: FX-SMALL (`small.bin`), FX-CD (`report été.pdf`), FX-SIDECAR (`file.iso`).
- The bound on a count is 2 s after the engine shows the change: D2's 1 s, and 1 s for the read itself and the harness's polling. Lead B notes the counts may trail a change by up to 500 ms (accepted in P-54), which is inside it.
- Steps:
  1. Add the three fixtures with the add dialog's defaults — wait: all Completed in the engine, bound 60 s; then the counts, bound 2 s.
     - Check 1.1 [D1, D2, D3]: All, Completed and Default read 3; Documents, Disk images and Other read 1; every other state and category reads 0; the title reads "All · 3". The expected numbers are worked out from the engine's own list of jobs.
  2. Click a row, `Ctrl+A`, `Delete` — wait: the dialog, bound 2 s.
     - Check 2.1 [D4, D5]: the title is "Remove 3 downloads from the list?".
     **Remove** — wait: the engine lists no download, bound 5 s; then the counts, bound 2 s.
     - Check 2.2 [D1, D2]: every sidebar item reads 0 and the list shows no row.
  3. Add FX-SMALL again — wait: one Completed download, bound 60 s. Kill the engine process in the guest — wait: another engine process answers, bound 60 s; then the counts, bound 5 s (the window has to notice the engine's return first).
     - Check 3.1 [D1, D2]: All, Completed and Default read 1 and every other item what the engine's list gives.
- Goal: the numbers are the engine's after each change.
- Not covered yet: more downloads than the list holds; a count read that fails and is retried; counts while a search or filter is in force (QA-LST-01 checks that a search leaves them alone).

## QA-LSU-02: More than 1,000 selected: five actions are disabled with a reason

- Platform: every desktop OS (run on Linux). Criticality C3. Added 2026-12-24 for #246.
- Documentation: `FEATURES.md` §F-5.1 Context menu: "**Copy URL**, **Open**, **Reveal**, **Edit…**, and **Re-download** act on up to 1,000 selected downloads. With more selected they are disabled, together, followed by one line that can't be chosen, "Select at most 1,000 downloads for these." … the multi-selection pane shows the same line under its actions, and their shortcuts show the toast "Select at most 1,000 downloads for this.". Every other action works at any size."
- Setup: 1,001 links to FX-TINY (1 KiB), told apart by `?n=1` … `?n=1001`, in a file opened in the guest's text editor, selected whole and copied with the real keyboard.
- Steps:
  1. `Ctrl+N`, `Ctrl+V`, wait until the dialog's drawn rows show no "Checking" twice 2 s apart (bound 300 s), press **Download** — wait: the engine lists 1,001 downloads, bound 120 s.
     - Check 1.1: it does.
  2. Click the first row, `Ctrl+A`, `Shift+F10` — wait: the menu opens, bound 5 s.
     - Check 2.1: Copy URL is listed; each of the five capped actions that is listed is disabled; the line follows once; Remove… is not disabled.
     - Check 2.2 (after `Esc`): the pane reads 1,001 selected and shows the line.
  3. `Ctrl+C`, then `Ctrl+E` — wait: a toast, bound 5 s each.
     - Checks 3.1, 3.2: the toast reads "Select at most 1,000 downloads for this."; no sheet opens.
- Stated gaps: every selected download removed elsewhere; the engine away; reconnecting with the Edit sheet open; Re-download (needs a failed download in the selection).

## QA-LSU-03: No failed-load banner is left after the engine ends or is held

- Platform: Linux. Criticality C2. Added 2026-12-25 by QA B for #408 (fixes #278).
- Documentation: `FEATURES.md` §F-5.1 Sidebar: "Every banner about a failed load in the main window goes in the same way when a read of what it names answers. … Each of those loads, after a failed read, is read again after 1 s, then 2 s, doubling up to 30 s, and when the engine connection returns, until it answers."
- Fixtures: FX-TINY.
- Steps:
  1. Add FX-TINY through the dialog — wait: tiny.bin Completed, bound 60 s. Read the engine's processes in the guest (`ps -C bitwired -o pid=,stat=,lstart=`). End the engine with `pkill -x bitwired`; read the window each second for 12 s; then wait, bound 45 s, until it reads "Connected ·", lists tiny.bin and shows no line holding "couldn't load your". Nothing is clicked.
     - Check 1.1: it does, and one engine runs whose pid is not the ended one's.
  2. Hold the running engine with `kill -STOP` for 45 s, reading the window every 5 s; let it run with `kill -CONT`; wait as in step 1, bound 40 s.
     - Check 2.1: it does. Whether a banner showed while the engine was held is recorded.
- Goal: after the engine has been away, the window shows the person their downloads again with no stale banner, by itself.
- What this does not reach: the banner going. In the runs so far no failed-load banner ever showed (the engine's return is a new connection, and a held engine's reads wait instead of failing), so #408's own path (a read fails, the banner shows, a later read answers, the banner goes) is NOT REACHED in the real app. QA knows no way for a person to make one read fail while the connection holds.
- Seen on the way: the ended engine stays in the process list, not collected (#443).
