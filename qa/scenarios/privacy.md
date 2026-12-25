# Privacy: crash reports kept on this computer, and private downloads

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Preconditions as in
[add.md](add.md) unless the scenario says otherwise; Teardown: revert the VM
to `qa-base`. Every scenario here checks privacy, so each carries the
capture of every connection the run made ([criteria §6](../criteria.md#6-evidence-a-run-must-carry)).

Built in part: crash reports are written since #245 (main 8ebf371d), turned
on only with `bitwire config set telemetry.crash_reports true`; FEATURES
§F-7.3 says "no screen yet shows, saves or removes a report", and `docs/TODO.md`
lists the **Keep crash reports** switch, the next-launch preview and the QA
crash trigger as not built. Until the trigger exists a crash cannot be caused
by hand (a signal leaves no report, issue #479), so QA-CRH-01 to QA-CRH-03
stay NOT BUILT except their checks marked *scored now*, and QA-CRH-04 covers
what can be reached. Of private jobs FEATURES says "This is not built yet:
until it is, `--private` is not an option, and every job keeps its history.";
those checks are NOT BUILT.

Documentation quoted by several scenarios:

- P1 `FEATURES.md` §F-7.3: "**Crash reports** are an opt-in, off by default (`telemetry.crash_reports`). With them on, a crash saves a report on this computer, at most 10 kept, holding Bitwire's version, the system, and where in Bitwire it failed, and never a message, a path, a link, a file name, or anything about a download. The next launch shows the report exactly as saved, with **Save report…** and a link to report the problem. Nothing is sent anywhere."
- P2 `FEATURES.md` §F-7.3: "Bitwire collects no usage statistics and shows no switch for them while it has nowhere to send them."
- P3 `FEATURES.md` §F-5.1 Settings, **Privacy**: "Bitwire sends no usage statistics and no crash reports (F-7.3)."
- P4 `FEATURES.md` §F-7.3: "Private jobs (`--private`): no history entry after completion, no host profile, no origin URL in the file marker."
- P5 `FEATURES.md` §F-5.1 Add dialog, **Advanced**: "user agent, referrer, and a **Private download** toggle (F-7.3)."
- P6 `FEATURES.md` §F-5.1 Job list, Columns, Name: "lock icon for private jobs".
- P7 `FEATURES.md` §F-4.2: "OS origin marker applied with the origin URL (NFR-S6); private jobs record no URL."

How a crash is caused (architecture decision A-100, answering QA-QB1): the
build under test for these scenarios is main built with the non-default
`qa-crash` feature, which adds only a trigger: with `BITWIRE_QA_PANIC=<point>`
set, the process panics through the product's own hook and report code
(`start`: the main thread after the hook is installed; `ready`: a worker task
once the engine listens, the shell's window shows, or the CLI has its engine
connection; `thread`: a plain thread, engine only). Each report states the
feature. "Cause a crash of the engine" below means starting it with
`BITWIRE_QA_PANIC=ready` unless a step names another point. Also by A-100:

- A process ended by a signal is not a panic: with the switch on it writes no
  report, the next launch offers nothing, and the next launch works normally
  (the engine starts, the shell restarts it as usual). Scored as expected.
- "Nothing is sent" is scored against a baseline run of the same steps with no
  crash: any connection in the crash run that the baseline lacks is a FAIL; a
  diff of the file system over the run shows nothing written outside the data
  folder's `crashes` folder, the log files, and the file chosen in
  **Save report…**; and the report's id and panic location appear in no
  clear-text packet of the capture.
- The ten-report cap is tested with copies of one real report (same naming,
  distinct earlier times), never hand-made files, then a real eleventh crash.

## QA-CRH-01: Crash reports are off until the person turns them on

- Journey: use Bitwire without it keeping any record of a crash.
- Criticality: C1 (a privacy promise, G7). Tier: MVP.
- Documentation: P1, P2, P3.
- Steps:
  1. Fresh profile; start the app and finish the first launch with its defaults — wait: main window, bound 30 s.
     - Check 1.1 [P1] *scored now*: `settings.get` has no `telemetry.crash_reports` that is true (false, or absent while not built).
     - Check 1.2 [P2] *scored now*: `settings.get` has no key for usage statistics that is true, and Settings shows no switch for usage statistics in any section (searched with the settings search field for "usage" and "statistics").
  2. Open Settings → Privacy — wait: the section, bound 5 s.
     - Check 2.1 [P1]: a **Keep crash reports** switch, off, with text saying what a report holds and that nothing is sent. The text is recorded as the app exposes it.
     - Check 2.2 [P3]: the section says Bitwire sends no usage statistics and no crash reports.
  3. Add FX-LARGE and, while it downloads, cause a crash of the engine; wait: the window's "Engine stopped. Reconnecting…" banner, then connected, bound 30 s.
     - Check 3.1 [P1] *scored now*: no file exists under the data folder's `crashes` folder, and no file anywhere in the data, config or cache folders was created by the crash that holds the fixture's URL, host or file name.
  4. Quit and start the app again — wait: main window, bound 15 s.
     - Check 4.1 [P1]: no report is offered.
     - Check 4.2 [P1] *scored now*: the connection capture for the whole run holds only the fixture server's address.
- Goal: with the switch off, a crash leaves no report and nothing leaves the computer.
- Keyboard-alone variant: Settings by `Ctrl+,`, the section by arrow keys in the section list, the switch reached by `Tab`.

## QA-CRH-02: A crash with crash reports on

- Journey: keep a record of a crash, read it, and save it to send to the project by hand.
- Criticality: C1. Tier: MVP.
- Documentation: P1; D1 `FEATURES.md` §F-5.1 Engine connection, table row "Engine stopped mid-session": "Banner: "Engine stopped. Reconnecting…" with **Restart engine**; job list keeps its last data, dimmed; job actions disabled"; D2 same table, "Reconnected": "Banner clears; status bar shows connected".
- Fixtures: FX-LARGE, added with a custom header `X-QA-Secret: s3cr3t-marker` and saved as `marker-name.bin` in `/home/qa/Downloads/marker-folder`, so the link, the folder, the file name and the header value are searchable strings.
- Steps:
  1. Settings → Privacy → turn **Keep crash reports** on — wait: `telemetry.crash_reports` true, bound 5 s.
  2. Add the fixture as above; while it downloads, cause a crash of the engine — wait: the banner of D1, then D2, bound 30 s.
     - Check 2.1 [P1]: exactly one new file under the data folder's `crashes` folder.
     - Check 2.2 [P1]: it holds Bitwire's version (the build's), the system (the guest's OS name and version), and where in Bitwire it failed.
     - Check 2.3 [P1]: it holds none of: the fixture's URL, host or port, `marker-name`, `marker-folder`, `/home/qa`, the user name `qa`, `s3cr3t-marker`, the job's id, or the panic's message.
     - Check 2.4 [D1, D2]: the download resumes and completes with the fixture's SHA-256 (the crash loses no data).
  3. Quit and start the app again — wait: the report is offered, bound 15 s.
     - Check 3.1 [P1]: the app shows the report; its text as the app exposes it is byte-for-byte the file's content.
     - Check 3.2 [P1]: **Save report…** and a link to report the problem are shown. The link's address is recorded; it holds nothing from the report (no query string built from it).
  4. Choose **Save report…**, save to `/home/qa/Documents/report.json` in the system dialog — wait: the file exists, bound 30 s.
     - Check 4.1 [P1]: the saved file's SHA-256 equals the report file's.
  5. Dismiss the report; quit and start again — wait: main window, bound 15 s.
     - Check 5.1 [P1]: recorded only: whether a report already shown is offered again is not stated; sent to the product owner if it is (UNCLEAR until ruled).
     - Check 5.2 [P1]: the connection capture for the whole run holds only the fixture server's address: nothing was sent when the crash happened, at the next launch, when the report was shown, or when it was saved. The link was not followed.
  6. Repeat steps 2 and 3 with a crash of the desktop shell in place of the engine.
     - Check 6.1 [P1]: a report for the shell is saved and offered the same way.
- Goal: the report exists, says where Bitwire failed, says nothing about the person's downloads, and stays on the computer.
- Keyboard-alone variant: the switch, the report view, **Save report…** and the dialog by keyboard; focus is inside the report view when it opens.

## QA-CRH-03: At most ten reports are kept

- Journey: Bitwire crashing often does not fill the disk.
- Criticality: C3. Tier: MVP.
- Documentation: P1.
- Steps:
  1. Crash reports on; cause one crash; copy its report nine times under the code's naming with distinct earlier times (ten kept); cause an eleventh crash.
     - Check 1.1 [P1]: exactly ten files in `crashes`; the oldest is gone and the newest is the real one.
  2. Turn **Keep crash reports** off; cause a crash.
     - Check 2.1 [P1]: no new file. Whether the ten kept stay or go when the switch is turned off is not stated; recorded, and sent to the product owner (UNCLEAR until ruled).
  3. Crash reports on; end the engine with `SIGKILL`, then with `SIGSEGV`; start the app again each time — wait: main window and connected, bound 30 s.
     - Check 3.1 [P1; A-100 Q2]: no report is written and none is offered; the engine starts and the list is as before.
- Goal: never more than ten, and nothing for a crash the hook cannot see.

## QA-CRH-04: Crash reports: off by default, turned on from the CLI, and what a process ended by a signal leaves

- Platform: Linux. Criticality C1. Added 2026-12-25 by QA B for #245.
- Documentation:
  - D1 `FEATURES.md` §F-7.3: "**Crash reports** are an opt-in, off by default (`telemetry.crash_reports`)."
  - D2 same: "With it on, a crash of the engine or of the desktop app once it has reached the engine, or an error one of them caught, saves a report in the data folder's `crashes` folder, the newest 10 kept and older ones removed the next time Bitwire starts"
  - D3 same: "holding Bitwire's version, the system, and where in Bitwire it failed, and never a message, a path, a link, a file name, or anything about a download"
  - D4 same: "for now the setting is turned on only with `bitwire config set telemetry.crash_reports true`"
  - D5 same: "Nothing is sent anywhere."
  - D6 `ARCHITECTURE.md` §12.2: each of `bitwired`, the desktop shell and the CLI installs the panic hook of `bw-crash`; only a panic writes a report.
- Preconditions: a firewall counter in the guest (`nft`) counts every new connection the person's user opens to anything but this machine and the fixture server, from before the app starts.
- Steps:
  1. Start the app. `bitwire config get telemetry.crash_reports`; list `~/.local/share/bitwire/crashes`; open Settings and record its sections.
     - Check 1.1 [D1]: the key reads false and the folder holds no report (`.json`); a run's lock file there is not a report.
  2. Add FX-SMALL and let it complete, so a link and a file name exist. End the running engine with `kill -ABRT`; wait 5 s.
     - Check 2.1 [D1]: no report.
  3. `bitwire config set telemetry.crash_reports true`.
     - Check 3.1 [D4]: exit 0, prints `true`, and `settings.get` reads true.
  4. End the running engine with `kill -ABRT` and the running desktop app with `kill -SEGV`, 5 s after each list the folder and read every report.
     - Check 4.1 [D2, D3, D6]: at most 10 reports; none holds `/home/`, `small.bin`, the fixture server's address, `http://` or `https://`. How many reports the two signals left is recorded, not judged (issue #479).
  5. `bitwire config set telemetry.crash_reports false`; end the engine with `kill -ABRT`.
     - Check 5.1 [D1]: no report was added.
  6. Read the firewall counter.
     - Check 6.1 [D5]: 0 new connections.
- Goal: nothing is kept until the person asks, the setting works from the CLI, and nothing leaves the computer.
- A process is ended only by its live pid: an engine that ended can stay listed as a dead process (issue #443).
- Not reachable by hand until the QA crash trigger: a report's text, the cap of 10 across runs, and a running process's reports not being removed by another process.

## QA-PRV-01: A private download leaves no history

- Journey: download a file without Bitwire remembering where it came from.
- Criticality: C1 (a privacy promise, G7). Tier: MVP.
- Documentation: P4, P5, P6, P7; D1 `FEATURES.md` §F-5.1 Add dialog: "Until Private download is built (see [TODO](TODO.md)), the section holds connections, speed limit, headers, cookies, sign-in, user agent, and referrer."
- Fixtures: FX-PRIVATE, a new fixture added with this scenario's harness code: FX-SMALL's bytes at `/private-marker/small.bin`, so the link has a searchable string; FX-SMALL as the control.
- Steps:
  1. Open the add dialog, enter the marker URL, open **Advanced** — wait: the section, bound 5 s.
     - Check 1.1 [D1] *scored now*: while not built, **Advanced** has no **Private download** toggle and holds the seven controls D1 names.
     - Check 1.2 [P5]: a **Private download** toggle, off, last in **Advanced**.
  2. Turn it on; **Download** — wait: the job is in the list, bound 10 s.
     - Check 2.1 [P6]: its Name cell has a lock icon whose accessible name says the download is private; the control job added without the toggle has none.
  3. Wait: the file is complete on disk, bound 60 s.
     - Check 3.1 [P4]: the file has the fixture's SHA-256.
     - Check 3.2 [P4]: the job is not in the **Completed** view, in **All**, or in a search for `private-marker`; the control job is in all three.
     - Check 3.3 [P4, P7]: the file carries no origin URL (Linux: no `user.xdg.origin.url` or `user.xdg.referrer.url` extended attribute); the control file carries the control URL.
     - Check 3.4 [P4]: after the app and the engine are quit, the string `private-marker` appears nowhere in the data, config, cache and log folders (database, write-ahead log and log files searched as bytes); the control URL's host has a host profile and the marker run added none (the engine's host profile read, or the database table, before and after).
  4. Start the app again — wait: main window, bound 15 s.
     - Check 4.1 [P4]: the private job is still absent; the control job is present.
- Goal: once a private download completes, Bitwire holds no record of its link.
- Keyboard-alone variant: **Advanced** opened and the toggle switched by `Tab` and `Space`.
- Open points, sent to the product owner when the feature lands if the docs still do not say: what the list shows for a private job at the moment it completes (leaves at once, or stays until the app closes), whether Undo, the tray's recent downloads and the completion notification show it, and what a private job that fails or is cancelled leaves behind.
