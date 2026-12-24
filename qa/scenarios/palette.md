# The command palette

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Criticality C2; Tier MVP;
Preconditions as in [add.md](add.md); Teardown: revert the VM to `qa-base`.
Every step is done on the real keyboard: the palette is a keyboard tool.

Documentation quoted by several scenarios, all from `FEATURES.md` §F-5.1
Command palette:

- C1 table, Opened by: "`⌘/Ctrl+K`"
- C2 table, Placeholder: ""Type a command or search downloads""
- C3 table, Keyboard: "`↑/↓` move, `Enter` runs and closes, `Esc` closes"
- C4 table, Focus: "Closing it, by `Esc` or by running an item, returns focus to the control that had it when it opened; the item runs after that, so a sheet it opens returns focus to the same control"
- C5 table, Accessibility: "ARIA combobox with listbox; result count announced"
- C6 table, Matching: "Commands (Selection, Go to, Commands, Plugin actions): fuzzy over labels and aliases ("speed" finds "Set speed limit"). The **Downloads** group is the exception: the engine's search (F-3.4), by the words of a job's name, URL, and host, each word of the query matching the start of a word, and the newest five matches first"
- C7 "An empty query lists the 5 most recent commands, then **Commands**. No match shows one row, "Search downloads for '{query}'", which closes the palette and fills the job list's search field."
- C8 input table: "A URL | "Add {url}" (add dialog, prefilled)"; "`limit 5`, `limit 500k` | "Set speed limit to 5 MB/s""; "`limit off` | "Remove speed limit""
- C9 "A **Go to** row reads "Go to {view}""; ""Go to Settings: {section}" opens the settings window on that section."
- C10 "**Pause all** is listed while any job is running or waiting, **Resume all** while any is paused, and neither while the engine is away. The current theme and density are not offered again. `⌘/Ctrl+K` while the palette is open closes it, and while a sheet or dialog is open it does nothing."
- C11 "**Commands** (Add download, Pause all or Resume all, Set speed limit to Unlimited or each preset, Theme System/Light/Dark, Density, Restart engine, Check for updates)"

## QA-PAL-01: Open, read, move, and close the palette

- Journey: find out what Bitwire can do without the mouse.
- Documentation: C1–C5, C7, C10, C11; D1 table, Form: "Floating panel over a dimmed main window, 560 pt wide, its top at one third of the window height; search field and up to 8 visible result rows".
- Steps:
  1. Main window focused on the search field (`Ctrl+F`); press `Ctrl+K` — wait: the palette's field, bound 5 s.
     - Check 1.1 [C1, C2]: the palette is open, its field focused, placeholder "Type a command or search downloads".
     - Check 1.2 [C5]: the field has role combobox and controls a listbox; a live region gives the result count (its text recorded).
     - Check 1.3 [C7, C11]: with no command run yet, the list is **Commands**: Add download, Set speed limit to each preset (1, 5, 10 MB/s; not Unlimited, the limit in effect), the two themes and the density not in effect, Restart engine, Check for updates; neither Pause all nor Resume all (no jobs) [C10].
     - Check 1.4 [D1]: the panel is 560 px wide (scale 1) with its top at one third of the window's height, and a layer that is not transparent covers the whole window behind it (read from the page's computed style, not from pixels). Under P-76: with 8 or more results 8 rows are wholly visible, headings not counted, and no row is cut by the list's edge.
  2. `↓` twice, `↑` once — wait: the active row changes, bound 2 s each.
     - Check 2.1 [C3]: the active row (`aria-activedescendant`) moves down two and up one, and is drawn highlighted.
  3. `Esc` — wait: the palette is gone, bound 2 s.
     - Check 3.1 [C3, C4]: closed; focus is back in the search field, where the next typed key lands.
  4. `Ctrl+K`, then `Ctrl+K` again.
     - Check 4.1 [C10]: the second press closes it.
  5. Open the add dialog (`Ctrl+N`), press `Ctrl+K`.
     - Check 5.1 [C10]: nothing opens over the dialog.
- Goal: the palette opens, lists the commands, and gives the focus back.

## QA-PAL-02: Run commands from the palette

- Journey: change the theme, set a speed limit, and jump to a view by typing.
- Documentation: C3, C4, C6, C7, C8, C9, C10; D1 `FEATURES.md` §F-5.1 Status bar (sentence for the speed limit text, quoted with the harness code).
- Fixtures: FX-LARGE.
- Steps:
  1. `Ctrl+K`, type `dark`, `Enter` — wait: the window is dark, bound 3 s.
     - Check 1.1 [C3, C11]: the top row is the Dark theme command; `Enter` closes the palette and the page's root takes the dark theme (its `data-theme` attribute; the colours on screen are in the picture, not judged).
  2. `Ctrl+K`, type `theme light`, `Enter`; then `Ctrl+K` with an empty query.
     - Check 2.1 [C7, C10]: the list starts with **Recent**, whose first row is "Theme: Dark"; "Theme: Light", the theme in effect, is listed nowhere. (A command just run that sets what is now in effect is not offered, so it is not in **Recent** either until something else is in effect.)
  3. Type `speed`.
     - Check 3.1 [C6]: "Set speed limit to …" rows are found.
  4. Replace with `limit 500k`, `Enter` — wait: `limits.download` set, bound 2 s.
     - Check 4.1 [C8]: the top row, without a heading, reads "Set speed limit to 500 KB/s"; after `Enter` the engine's limit is 500 KB/s and the status bar says so.
  5. `Ctrl+K`, `limit off`, `Enter`.
     - Check 5.1 [C8]: the row reads "Remove speed limit"; the limit is removed.
  6. `Ctrl+K`, type `completed`, `Enter` — wait: the view, bound 3 s.
     - Check 6.1 [C9]: the row reads "Go to Completed"; the Completed view is current.
  7. `Ctrl+K`, type `settings conn`, `Enter` — wait: the settings window, bound 10 s.
     - Check 7.1 [C9]: "Go to Settings: Connections" opens the settings window on Connections.
  8. Add FX-LARGE; while it downloads, `Ctrl+K`, type `pause all`, `Enter` — wait: the job is Paused, bound 5 s.
     - Check 8.1 [C10]: **Pause all** is listed and pauses it; reopened, **Resume all** is listed and **Pause all** is not.
- Goal: each command typed does what its row says.

## QA-PAL-03: Find a download, add a link, and search from the palette

- Journey: reach a download or start one from the palette.
- Documentation: C6, C7, C8; D1 "**Downloads** (up to 5 jobs; choosing one selects it and opens the detail pane"; D2 "a query of some of a name's letters, such as "ubnt", no longer finds ubuntu.iso (a word of the query must start a word of the job, so "ubu" and "ubuntu" still do), and a host matches the jobs from that host"; D3 "Choosing it, by `Enter` or a click, closes the palette, gives focus back as for any item, then replaces whatever the field held with that text and puts the focus in the field, so the next key edits the search."
- Fixtures: FX-SMALL, FX-CD, FX-SIDECAR, added one at a time in that order and completed, so the newest is not in doubt.
- Steps:
  1. `Ctrl+K`, type `sma`.
     - Check 1.1 [C6, D1]: a **Downloads** group lists `small.bin`.
     - Check 1.2 [P-96]: once the list has held still, the highlighted row is the first row, `small.bin`. P-96, for FEATURES §F-5.1 Command palette, Keyboard: "After each change of the query the first row that can be chosen is highlighted, also when a group arrives later and is placed above; once the person moves the highlight, results that arrive keep it on their row."
  2. Move the highlight to it with the arrow keys if it is elsewhere, `Enter` — wait: the detail pane, bound 3 s.
     - Check 2.1 [D1]: `small.bin` is selected and the detail pane shows it.
  3. `Ctrl+K`, type `mll`.
     - Check 3.1 [D2]: no download is found (letters inside a word do not match).
  4. Replace with `10.0.2.100`.
     - Check 4.1 [D2]: the three downloads from that host are listed, newest first.
  5. Replace with `zzzz`.
     - Check 5.1 [C7]: one row, "Search downloads for 'zzzz'"; the count says "No matches".
  6. `Enter` — wait: the search field focused, bound 2 s.
     - Check 6.1 [C7, D3]: the palette is closed; the list's search field holds `zzzz` and has the focus.
  7. `Ctrl+K`, type the FX-SMALL link.
     - Check 7.1 [C8]: the top row reads "Add {url}" with the link.
  8. `Enter` — wait: the add dialog, bound 5 s.
     - Check 8.1 [C8]: the add dialog is open with the link in its field.
- Goal: downloads are found by the start of their words, and a typed link starts an add.
