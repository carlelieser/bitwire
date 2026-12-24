# Adding downloads

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Preconditions: VM at its
`qa-base` snapshot, app installed from the run's build, first launch
completed with **Skip setup** (QA-WEL-01), download folder the OS Downloads
folder; Teardown: revert the VM to `qa-base`.

## QA-ADD-01: Add one link and get the right file

- Journey: paste a link, see what it is, download it, and find the right file.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-1.1: "Paste or type one or more URLs; Bitwire probes each and shows name, size, and type before starting"
  - D2 `FEATURES.md` §F-5.1 Add dialog: "**Opened by** `⌘/Ctrl+N`"
  - D3 `FEATURES.md` §F-5.1 Add dialog, Layout, one URL: "2. Summary card: file-type icon, name, size, type."
  - D4 `FEATURES.md` §F-4.2: "Name precedence: user-supplied → `Content-Disposition` (RFC 6266, `filename*` first) → last URL path segment, percent-decoded → `download`."
  - D5 `FEATURES.md` §F-4.2: "Files appear at their final name only when complete and verified."
  - D6 `FEATURES.md` §F-5.1 Sidebar, States: Completed maps the engine state `Complete`.
  - D7 `DESIGN.md` §2 Content fundamentals: "Numbers: sizes and speeds with one decimal (\"4.4 GB\", \"24.3 MB/s\")"
  - D8 `FEATURES.md` §F-5.1 Columns, Size: "Total size in the OS convention (decimal on macOS, binary on Windows and Linux)"
- Fixtures: FX-SMALL, FX-CD.
- Steps:
  1. Press `⌘/Ctrl+N` in the main window — wait: add dialog visible, bound 2 s.
     - Check 1.1 [D2]: the add dialog opens with the URL field focused.
  2. Type the FX-SMALL URL — wait: summary card shows a size, bound 5 s.
     - Check 2.1 [D1, D3, D7, D8]: the card shows name `small.bin`, size "1.5 MB" (macOS) or "1.4 MB" (Windows, Linux), and a type.
  3. Press **Download** — wait: the job's state is Completed, bound 30 s.
     - Check 3.1 [D6]: the job is listed under Completed.
     - Check 3.2 [D5]: `small.bin` exists in the download folder with the fixture's SHA-256, and no other file was created there.
  4. Add FX-CD the same way — wait: Completed, bound 30 s.
     - Check 4.1 [D4]: the dialog's name and the saved file are `report été.pdf`, taken from `filename*`, with the fixture's SHA-256.
- Goal: both files are in the download folder with the right bytes and names.
- Keyboard-alone variant: steps 1–4 with `⌘/Ctrl+N`, typing, `Tab` to **Download**, `Enter`.

## QA-ADD-02: Add several links at once, with bad lines

- Journey: paste a list of links, some broken, and get a job for each good one.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-1.1: "Multi-line paste or a `.txt` file (one URL per line) creates one job per line; invalid lines are listed, not dropped silently."
  - D2 `FEATURES.md` §F-5.1 Add dialog, messages: "\"{n} lines aren't valid URLs and were skipped.\"" with action "**Show lines**"
  - D3 `FEATURES.md` §F-5.1 Add dialog, messages, Probe failed: "the HTTP status the server answered with its reason phrase (\"404 Not Found\")" and "Row unchecked"
  - D4 `FEATURES.md` §F-5.1 Add dialog, Accept: "a row answering 404 is unchecked with \"404 Not Found\""
- Fixtures: FX-SMALL, FX-CD, FX-SIDECAR, FX-404.
- Steps:
  1. Copy six lines the way a person does (type them into the desktop's text editor, select all, copy): the URLs of FX-SMALL, FX-CD, FX-SIDECAR, FX-404, and the texts `not a link` and `www example`; give Bitwire's window the focus and press `⌘/Ctrl+V` outside a text field — wait: the dialog lists rows and none is "Checking…", bound 5 s.
     - Check 1.1 [D1]: four rows are listed.
     - Check 1.2 [D2]: the alert reads exactly "2 lines aren't valid URLs and were skipped."; **Show lines** reveals both lines.
     - Check 1.3 [D3, D4]: the FX-404 row is unchecked, status "Failed", second line "404 Not Found".
  2. Press **Download** — wait: three jobs Completed, bound 60 s.
     - Check 2.1 [D1]: exactly three jobs exist; each file has its fixture's SHA-256.
- Goal: three right files, the bad line and the 404 shown, not silently dropped.
- Keyboard-alone variant: the paste, then `Tab` to **Show lines** and **Download**.

## QA-ADD-03: Adding a link that is already in the list

- Journey: add a link a second time and be asked what to do.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-1.1: "A URL equal to an existing job's prompts: skip / add again / replace."
  - D2 `FEATURES.md` §F-5.1 Add dialog, messages: "\"Already in downloads ({state})\"" with "Segmented control: **Skip** (default), **Add again**, **Replace**" and "Skipped rows excluded"
- Fixtures: FX-SMALL.
- Steps:
  1. Add FX-SMALL and let it complete (QA-ADD-01 steps 1–3).
  2. Open the add dialog and type the same URL — wait: the row shows a duplicate line, bound 5 s.
     - Check 2.1 [D2, P-32]: the row reads "Already in downloads (completed)" (the State column's name in lower case) with **Skip** selected.
  3. With every row on **Skip**, close the dialog with `Esc` (P-32: **Download** is disabled when nothing would be added) — wait: the dialog closes, bound 5 s.
     - Check 3.2 [P-32]: before closing, **Download** is disabled and the line "Nothing to add: these links are already in downloads." is beside it.
     - Check 3.1 [D2]: the list still holds one job for the URL; no new file.
  4. Repeat step 2, choose **Add again**, press **Download** — wait: a second job Completed, bound 30 s.
     - Check 4.1 [D1]: two jobs exist; the second file is saved under a free name (see QA-FIN-01).
- Goal: the person is asked, and each choice does what it says.
- Keyboard-alone variant: arrow keys in the segmented control.
