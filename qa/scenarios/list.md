# The job list and the sidebar

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Teardown: revert the VM
to `qa-base`. Downloads a scenario needs before its subject are added
through the add dialog, which is not what it checks.

## QA-LST-01: Find a download among many

- Journey: see at a glance what is downloading, finished or paused, and find
  one download by searching, filtering, or choosing a view.
- Criticality: C1. Tier: MVP.
- Documentation (`docs/FEATURES.md`):
  - D1 §F-5.1 Sidebar: "Each item shows a live count"; Counts: "**All** is
    every job, history included; a state's is the jobs in the engine states
    of its group"; Categories: "Every category, empty or not, each with its
    count"; §F-3.3 categories by extension
  - D2 §F-5.1 Job list, Header: "View title | Left | Sidebar item name and
    job count in secondary text: \"All · 1,284\""
  - D3 §F-5.1 Job list, Header: "`⌘/Ctrl+F` focuses; matches name, URL,
    host (F-3.4) 150 ms after the last keystroke"; Search: "The count beside
    the view's name reads \"12 of 1,284\""; Sidebar, Counts: "a search
    changes the count beside the view's name … and no sidebar number"
  - D4 §F-5.1 Job list, Search: "A search that finds nothing shows \"No
    results for \"{query}\"\" with **Clear search**, which empties the field
    and puts the focus in it"
  - D5 §F-5.1 Job list, Search: "`Esc` in a field that holds text clears it
    and keeps the focus."
  - D6 §F-5.1 Job list, Filter: "The button reads \"Filter\", and \"Filter
    · {n}\" with `n` filters in force"; "Filters apply as they are set, with
    no Apply button and no wait"
  - D7 §F-5.1 Sidebar: "States — each job appears in exactly one"
- Preconditions: `qa-base`, first launch done. FX-SMALL, FX-CD and
  FX-SIDECAR added in one add dialog and completed; FX-LARGE added, then
  paused with `Space` once past 5 %.
- Fixtures: FX-SMALL, FX-CD, FX-SIDECAR, FX-LARGE.
- Steps:
  1. Start the app; wait for the main window, bound 30 s, and for the
     sidebar counts, bound 5 s.
     - Check 1.1 [D1]: All 4, Paused 1, Completed 3, the other states 0,
       Default 4, Documents 1, Disk images 1, Other 2, the other categories 0.
     - Check 1.2 [D2]: the title reads `All · 4` and the list shows
       small.bin, report été.pdf, file.iso and large.bin.
  2. `Ctrl+F`, type `report` — wait: one row, bound 1 s. Select the text,
     type `zzzz` — wait: "No results", bound 2 s. Click **Clear search** —
     wait: four rows, bound 2 s. Type `iso` — wait: file.iso alone, bound
     2 s. `Esc` — wait: four rows, bound 2 s.
     - Check 2.1 [D3]: the field has the focus; only report été.pdf is
       listed; the title reads `All · 1 of 4`; no sidebar number changed.
     - Check 2.2 [D4]: `No results for "zzzz"` with **Clear search**; after
       it, the field is empty and focused, and the four rows are back.
     - Check 2.3 [D5]: after `Esc` the field is empty and still focused, and
       the four rows are back.
  3. Open **Filter**, tick **Paused** — wait: large.bin alone, bound 1 s.
     Untick it, `Esc`, and choose **Paused** in the sidebar — wait: title
     `Paused · 1`, bound 2 s.
     - Check 3.1 [D6]: large.bin alone, at once; the button reads `Filter ·
       1`.
     - Check 3.2 [D2, D7]: the title reads `Paused · 1` and large.bin is the
       only row.
- Goal: every check met.
- Keyboard-alone variant: steps 1 and 2 are already keyboard; step 3 by
  `Tab` to **Filter**, `Enter`, `Tab` to **Paused**, `Space`, then `Esc`,
  and the sidebar by arrow keys and `Enter`. Not yet automated.
