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
     - Check 3.2 [P-32; FEATURES §F-5.1 Add dialog, messages, Nothing to add; DESIGN Field message, P-113]: before closing, **Download** is unavailable (`disabled`, or `aria-disabled="true"` and still focusable, as DESIGN says an unavailable button is) and the line "Nothing to add: these links are already in downloads." is beside it.
     - Check 3.1 [D2]: the list still holds one job for the URL; no new file.
  4. Repeat step 2, choose **Add again**, press **Download** — wait: a second job Completed, bound 30 s.
     - Check 4.1 [D1]: two jobs exist; the second file is saved under a free name (see QA-FIN-01).
  5. Open the add dialog, type the link twice, the second time with a login (`http://qa@…`), as two rows the engine takes for one link (the same text twice makes one row), choose **Add again** on every row that offers it, press **Download**, and wait 10 s for a second new download.
     - Check 5.1 [FEATURES §F-5.1 Add dialog, duplicates: "until it is built, every row is asked about, checked or not, and a link given twice in one add shows no line; the add makes one download of it, from the first of its rows"; P-98, #372]: one new download, not two. The report names how many rows offered **Add again** (#372's open question).
- Goal: the person is asked, and each choice does what it says.
- Keyboard-alone variant: arrow keys in the segmented control.

## QA-ADD-20: One link given twice in an add, and duplicate answers that come late

- Platform: Linux. Criticality C2. Added 2026-12-25 by QA B for #248 (P-64) and the question in issue #372.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Add dialog: "until it is built, every row is asked about, checked or not, and a link given twice in one add shows no line; the add makes one download of it, from the first of its rows".
  - D2 the same section, messages: "Already in downloads ({state})" with "Segmented control: **Skip** (default), **Add again**, **Replace**".
  - D3 the same section: "The call is `read` scope, so the answer shows once the engine is reached; until then the row shows no status and the add decides, as it always does."
- Fixtures: FX-SMALL, FX-TINY. The dialog keeps one row for a line typed twice, so the link is given twice as the dialog lists apart: once plain and once with a made-up login in it (`qa:made-up@`).
- Steps:
  1. Open the add dialog and type both lines — wait: every row probed, bound 15 s.
     - Check 1.1 [D1]: two rows, no duplicate line on either.
     - Press **Download** — wait: small.bin Completed, bound 60 s; then 5 s.
     - Check 1.2 [D1]: one job and one file.
  2. Open the dialog and type both lines again.
     - Check 2.1 [D2]: the first row reads "Already in downloads (completed)" with **Skip** selected. What the second row shows is recorded (issue #372 asks whether it is offered a choice).
     - Choose **Add again** on every row that offers it and press **Download**; 15 s later read the engine.
     - Check 2.2 [D1]: two jobs in all: one more download, not two.
  3. Open the dialog, hold the engine with `kill -STOP` in the guest, type FX-SMALL's link; 5 s later read the dialog.
     - Check 3.1 [D3]: no duplicate line and no alert in the dialog. Whether **Download** is on is recorded.
     - Let the engine run with `kill -CONT` — wait: the duplicate line, bound 15 s, the dialog left open.
     - Check 3.2 [D3]: the row reads "Already in downloads (completed)".
  4. Type another spelling of the link, hold the engine, press `Esc` after 1 s, let the engine run, and 5 s later open the dialog again.
     - Check 4.1 [D3]: no row, no duplicate line, no alert.
     - Type FX-TINY's link — wait: probed, bound 15 s.
     - Check 4.2 [D2]: one row, no duplicate line.
- Stated gaps: the alert after three refused retries of the check (the real engine cannot be made to refuse it); "Same link as an earlier row" and its options note, not built (D1); two rows of one link that both show a choice, which this run did not produce; **Replace**; macOS and Windows.

## QA-ADD-21: The line beside an unavailable Download, and that it adds nothing

- Platform: Linux. Criticality C2. Added 2026-12-25 by QA B for #409 (P-113; fixes #255).
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Add dialog, messages: "Nothing to add … Beside **Download** | "Nothing to add: these links are already in downloads." when every checked row is a skipped duplicate; otherwise the line below the table", and below the table: "with no links, "Paste or type a link to download."; with only links that can't be downloaded, "None of these links can be downloaded yet."; otherwise, with none checked, "Select a link to download.""
  - D2 P-113, as Engineering gave it for #409: while a line shows, **Download** is unavailable but still takes focus by Tab (`aria-disabled`, not disabled) with a visible focus ring; Enter, Space, a click and Ctrl+Enter on it or in the links field add nothing; the line is **Download**'s description.
- Fixtures: FX-TINY, FX-404, and a made-up magnet link (a torrent row cannot be downloaded yet).
- Steps:
  1. Open the add dialog; type nothing.
     - Check 1.1 [D1, D2]: the line reads "Paste or type a link to download."; **Download** has `aria-disabled="true"`, is not `disabled`, and is described by the line.
     - Press Tab until **Download** has focus (at most 12 presses).
     - Check 1.2 [D2]: it takes focus and shows a focus ring (an outline or a shadow).
     - Press Enter, then Space; click **Download**; click the links field and press Ctrl+Enter; 3 s later read the dialog and the engine.
     - Check 1.3 [D2]: the dialog is open and the engine has no download.
  2. Type the magnet link — wait: the dialog steady.
     - Check 2.1 [D1]: "None of these links can be downloaded yet.", **Download** as in 1.1.
     - Type FX-404's link over it — wait: the row probed, bound 15 s.
     - Check 2.2 [D1]: the same line.
  3. Type FX-TINY's link over it — wait: probed and the dialog steady; untick its row.
     - Check 3.1 [D1]: "Select a link to download.", **Download** as in 1.1.
     - Tick it again.
     - Check 3.2 [D1]: no line; **Download** is available.
  4. Press **Download** — wait: tiny.bin Completed, bound 60 s. Open the dialog and type FX-TINY's link again — wait: probed.
     - Check 4.1 [D1]: "Nothing to add: these links are already in downloads.", **Download** as in 1.1.
     - Click the links field and press Ctrl+Enter; 3 s later read the dialog and the engine.
     - Check 4.2 [D2]: the dialog is open and the engine still has one download.
- Goal: a person who cannot press **Download** is told why, in the words for their case, and nothing they press adds a download.
- Not covered: what a screen reader says and how often (the line is announced once when it appears or changes); the moment a failed link is probed again, when the line reads "Select a link to download." (known, filed by Engineering); a torrent row on **Skip** that changes its job (P-32, not built).
