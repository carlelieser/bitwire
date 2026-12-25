# Settings sections: Categories, Proxies, Browser, Privacy, Plugins

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Criticality C2
([criteria §5](../criteria.md#5-criticality): settings, categories);
Preconditions as in [add.md](add.md) unless the scenario says otherwise;
Teardown: revert the VM to `qa-base`. Settings → Privacy is scored by
[QA-CRH-01](privacy.md).

Not built: `docs/TODO.md`, Settings window: "Sections for Proxies, Browser
integration, Privacy, and Plugins | Their features | With each feature". While that line
names a section, its checks are NOT BUILT, and the scored check is
QA-SET-00's. Categories is built (the line stopped naming it in #227).

## QA-SET-00: The sections the Settings window has

- Journey: look for a setting and see only what works.
- Tier: MVP.
- Documentation: D1 `FEATURES.md` §F-5.1 table, Settings row: "General, appearance, notifications, downloads, connections, limits, proxies, browser integration, categories, privacy, plugins (v0.2+), advanced"; D2 `FEATURES.md` §F-5.1 Settings: "Section list on the left (200 pt) with a search field filtering settings; section content on the right"; D3 `docs/TODO.md` Settings window, the line above.
- Steps:
  1. Start the app; `Ctrl+,` — wait: the Settings window, bound 10 s.
     - Check 1.1 [D1, D3]: the section list, in order, as the app exposes it. Every section D1 names is listed except those D3 still names; none D3 names is listed empty or as a dead entry.
     - Check 1.2 [D2]: typing a setting's name in the search field ("Download folder") leaves that setting's section and hides the others; clearing it restores the list.
  2. Open each listed section in turn by keyboard (arrow keys in the list) — wait: its content, bound 5 s each.
     - Check 2.1 [D2]: each shows content on the right and ends with **Restore defaults** (§Settings, Reset: "Each section ends with **Restore defaults**, behind a confirmation dialog").
- Goal: the window lists what main says is built, and nothing else.

## QA-SET-40: Every section shows the documented defaults

- Journey: open Settings on a new install and read what Bitwire will do.
- Tier: MVP.
- Documentation (all `FEATURES.md` §F-5.1 Settings):
  - D1 Window: "Separate, 760 × 560 pt, centered, single instance; opened by `⌘,` / `Ctrl+,`, the tray, or the app menu"
  - D2 **General** table: Download folder "OS Downloads folder"; Sort into category folders "Off"; Skip the add dialog "Off"; Clipboard monitor "Off; `.iso .zip .dmg .exe .msi .7z .rar`"; Check for updates automatically "On, Stable".
  - D3 **Appearance**: Theme "System"; Density "Comfortable".
  - D4 **Notifications**: "a switch per event, all on by default — Download finished, Download failed, Added while the window is hidden, Clipboard link detected"
  - D5 **Downloads** table: When a file already exists "Rename"; Look for published checksums "Off".
  - D6 **Connections** table: Per download 8; Per server 16; Total 64; Smallest segment "1 MiB"; Silent server timeout "30 s"; Show stalled after "10 s"; Retries per source 10; Longest requested wait "1 h".
  - (Downloads, since #234) "Keep history | Select: Forever, Days…, Items… … | Forever": checked in 2.4 and 3.1 from main bba7aaed on.
  - D7 **Limits** table: Limit download speed "Off"; Presets "1, 5, 10 MB/s". "Yield to other apps (`v1`, F-2.12; left out until built)" is not expected (P-51 answered QA-QB2, #232; the check asked for the row before that).
  - D8 **Advanced** table: Reserve disk space up front "Automatic"; If the server's file changes "Restart"; Skip certificate checks for "Empty" ("No hosts."), under "Downloads from these hosts aren't protected against tampering."; Stop engine when idle "10 min"; Data folder "Read-only path, **Reveal**".
  - D9 Reset: "Each section ends with **Restore defaults**, behind a confirmation dialog"
  - D10 `docs/TODO.md` Settings window: "General: open at login, language"; "Downloads: history retention; only **When a file already exists**, **Look for published checksums** and **Clear completed** are there"; "Advanced: diagnostics, experimental flags".
- Preconditions: fresh profile, the app started once.
- Steps:
  1. `Ctrl+,` on the real keyboard with the main window focused — wait: a second window, bound 10 s.
     - Check 1.1 [D1]: a separate Settings window opens; pressing `Ctrl+,` again opens no third window.
     - Check 1.2 (run last, so a window left behind disturbs no other check) [P-52, QA-QB4; to be FEATURES §F-5.1 Settings, Window: "opening it while it is open brings it to the front with focus, by the system's activation request where focus is guarded (Wayland's `xdg-activation`), and asks for attention if even that is refused."]: click the main window's title bar so Settings is behind it, press `Ctrl+,` — wait: Settings has the keyboard focus, bound 5 s. Added 2026-12-24 after P-52.
  2. Open each section in turn; record its text and each control's value as the app exposes it (role, name, value).
     - Check 2.1 [D2, D10]: General's values are D2's; rows D10 names as waiting are absent, and no other row of the table is missing.
     - Check 2.2 [D3]: Appearance.
     - Check 2.3 [D4]: Notifications: four switches, all on.
     - Check 2.4 [D5, D10]: Downloads.
     - Check 2.5 [D6]: Connections, each value and unit.
     - Check 2.6 [D7]: Limits.
     - Check 2.7 [D8, D10]: Advanced; the Data folder shown is the engine's data folder in the guest.
     - Check 2.8 [D9]: every section ends with **Restore defaults**.
  3. Compare with the engine: `settings.get`.
     - Check 3.1 [D2, D5–D8]: each engine key's value equals what its control shows.
- Goal: what the window shows on a new install is what the documentation says.
- Not built: rows D10 names.

## QA-SET-41: A change applies at once, a wrong value does not, and defaults come back

- Journey: tune a few settings, mistype one, and put a section back.
- Tier: MVP.
- Documentation (all `FEATURES.md` §F-5.1 Settings):
  - D1 Saving: "Every change applies immediately; no Save button. Text and number fields apply on blur or `Enter`"
  - D2 Invalid value: "Field message, error, under the field; the previous value stays"
  - D3 Accept: "every control's change is observable through `settings.get` within 1 s; … an invalid value leaves the previous value in effect."
  - D4 Connections: "Per download | Stepper | 1–32 | 8 | `connections.per_job`"; "A value outside the range, or one that would put Show stalled after at or past Silent server timeout, stays in the field with the reason and is not sent."; "The value applies as typed, in the largest unit that holds it exactly, so 60 sec reads back as 1 min."
  - D5 Downloads: "Changing the value to Overwrite asks first (Confirmation dialogs)"; "Overwrite moves an existing file with the same name to the Trash when a download completes."
  - D6 Confirmation dialogs, Restore section defaults: "Restore defaults for {section}?"; "Your changes in this section will be lost."; **Keep** / **Restore**.
  - D7 `FEATURES.md` §F-2.1: "Default up to 8 connections per job, 16 per host, 64 global; all configurable."
- Fixtures: FX-LARGE.
- Steps:
  1. Connections → Per download: type `1`, `Enter` — wait: `settings.get` `connections.per_job` is 1, bound 1 s.
     - Check 1.1 [D1, D3]: applied within the bound, with no Save button in the window.
  2. Per download: type `99`, `Enter` — wait: a message under the field, bound 2 s.
     - Check 2.1 [D2, D4]: the field keeps `99` with the reason under it; `connections.per_job` is still 1.
  3. Silent server timeout: `60` sec, `Enter` — wait: the setting, bound 1 s.
     - Check 3.1 [D4]: it reads back as 1 min.
  4. Show stalled after: `2` min, `Enter`.
     - Check 4.1 [D4]: stays in the field with the reason; not sent.
  5. Per download back to `1` (clearing step 2's text); add FX-LARGE in the main window — wait: Downloading, bound 20 s; then let 5 s of the paced file pass (wait: 10 MB received).
     - Check 5.1 [D7]: the fixture server's log shows one connection at a time for the file.
  6. Downloads → When a file already exists → Overwrite — wait: the dialog, bound 5 s.
     - Check 6.1 [D5]: a confirmation is asked first; its title, text and buttons recorded against the Confirmation dialogs table; choosing the safe button leaves Rename.
     - Check 6.2 [D5]: confirmed, the row says "Overwrite moves an existing file with the same name to the Trash when a download completes." and `storage.conflict` is `overwrite`.
  7. Connections → **Restore defaults** — wait: the dialog, bound 5 s.
     - Check 7.1 [D6]: "Restore defaults for Connections?", "Your changes in this section will be lost.", **Keep** and **Restore**; `Esc` and **Keep** change nothing.
     - Check 7.2 [D6]: **Restore** puts Per download at 8 and Silent server timeout at 30 s; Downloads' Overwrite (another section) is untouched.
- Goal: changes take effect at once, a wrong value changes nothing, and a section can be put back.
- Keyboard-alone variant: the whole scenario by `Tab`, arrows, `Space`, `Enter`.

## QA-SET-42: Settings while the engine is stopped

- Journey: open Settings when the engine has died.
- Tier: MVP.
- Documentation (`FEATURES.md` §F-5.1 Settings):
  - D1 Engine disconnected: "Inline alert, warning, atop the content: "Settings are unavailable while the engine is disconnected." with **Restart engine**; engine settings disabled, per-client settings stay editable"
  - D2 Accept: "with the engine stopped, Appearance stays editable and engine settings are disabled"
- Steps:
  1. Settings open on Connections; stop the engine so it stays down (the harness ends `bitwired` and holds its restart off the way QA-RES-02 does) — wait: the alert, bound 15 s.
     - Check 1.1 [D1]: the alert's text exactly, with **Restart engine**.
     - Check 1.2 [D1, D2]: every control in Connections is disabled.
  2. Appearance → Theme → Dark — wait: the window is dark, bound 2 s.
     - Check 2.1 [D2]: the theme changes in both windows (framebuffer, light and dark captures).
  3. **Restart engine** — wait: the alert clears, bound 30 s.
     - Check 3.1 [D1]: Connections' controls are enabled with the values they had.
- Goal: nothing can be changed that cannot be saved, and the person is told why.

## QA-SET-43: Settings comes forward after work in the main window

- Journey: get back to an open Settings window with the shortcut after downloading something.
- Tier: MVP. Added 2026-12-24: runs T1245 and T1249 saw Settings stay behind in this case, while QA-SET-40 check 1.2 (an empty main window) passes.
- Documentation: D1 P-52 (QA-QB4), to be `FEATURES.md` §F-5.1 Settings, Window: "opening it while it is open brings it to the front with focus, by the system's activation request where focus is guarded (Wayland's `xdg-activation`), and asks for attention if even that is refused."
- Fixtures: FX-SMALL.
- Steps:
  1. `Ctrl+,`; add FX-SMALL in the main window with the add dialog's defaults — wait: Completed, bound 60 s. Then `Ctrl+,` with no click first — wait: Settings has the keyboard focus, bound 5 s.
     - Check 1.1 [D1]: Settings has the keyboard focus and is in front (frame).
  2. Click the main window's title bar and then inside its list; `Ctrl+,` — wait: as in step 1.
     - Check 2.1 [D1]: Settings has the keyboard focus and is in front (frame).
  3. Click the main window's title bar and inside its list — wait: the main window has the focus, bound 5 s. Click the title bar again and press `Ctrl+,` straight after — wait: as in step 1.
     - Check 3.1 [D1]: Settings has the keyboard focus and is in front (frame). Added 2026-12-24: this is the sequence in which runs T1245, T1249 and T1313 saw Settings stay behind.
- Recorded with each check for A-114, as evidence and not scored: the focus each of the two web views reports before and after the key, and GNOME Shell's window list when the session lets a script read it. The urgency hint and a transient parent cannot be read from outside the app on Wayland; the frames show whether the dock marks the app.
- Goal: Settings is in front.

## QA-SET-44: Keep only the last downloads in history

- Journey: tell Bitwire to keep a short history, be asked before anything is removed, and keep the files.
- Tier: MVP. Added 2026-12-24 with #234 (main bba7aaed), which built the row.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Settings, Downloads: "Keep history | Select: Forever, Days…, Items… (number field for the last two); a value that would remove downloads now asks first (Confirmation dialogs) | Forever | `history.retention`"
  - D2 same: "Choosing Days… or Items… with no number yet sends nothing until one is entered, applied on `Enter` or when the field is left"
  - D3 same: "A value that would remove no download, now or once the clock is confirmed, is set without asking."
  - D4 `FEATURES.md` §F-3.4 Retention: "`forever`, `<N>d` (1 to 36500 days), or `<N> items` (1 to 1000000; `1 item` too), in any case; it reads back in that form, `1 item` for one."
  - D5 `FEATURES.md` §F-5.1 Confirmation dialogs, Keep history: "Remove all but the last download from history?"; one: "1 download will be removed from history. The file stays."; **Keep current setting** / **Remove from history**
  - D6 same section: "The safe button is the default and answers `Enter` and `Esc`"
- Fixtures: FX-SMALL, FX-SIDECAR.
- Preconditions: both downloaded and Completed; Settings → Downloads open.
- Steps:
  1. Read the row.
     - Check 1.1 [D1]: it shows Forever with no number field; `history.retention` is `forever`.
  2. Choose **Items…** — wait: a number field, bound 5 s; then 1 s.
     - Check 2.1 [D2]: the number field shows; `history.retention` is still `forever`.
  3. Type `5`, `Enter` — wait: `history.retention` is `5 items`, bound 1 s.
     - Check 3.1 [D3, D4]: no dialog; both downloads are still in the engine's list.
  4. Type `1`, `Enter` — wait: the dialog, bound 5 s.
     - Check 4.1 [D5, D6]: title and text exactly; **Keep current setting** has the focus; the other button is **Remove from history**.
  5. **Keep current setting** — wait: the dialog closes, bound 5 s.
     - Check 5.1 [D5]: `history.retention` is still `5 items`; both downloads are listed.
  6. Type `1`, `Enter`; **Remove from history** — wait: one download left in the engine's list, bound 5 s.
     - Check 6.1 [D4, D5]: `history.retention` is `1 item`; one download is listed; `small.bin` and `file.iso` are both still in `/home/qa/Downloads` with their fixtures' SHA-256.
- Goal: the history is shortened only after a yes, and no file is touched.
- Not covered yet: Days… (needs the clock and the `pending` texts), the refusal messages under the row, a value fixed by a variable, flag or policy, and the retention note on Completed (TODO).

## QA-SET-45: Keep history: when the number is saved, and the question while a change is under way

- Journey: change the number with the buttons and the keyboard, back out of the question, and confirm it while the engine is slow to answer.
- Tier: MVP. Added 2026-12-24 with #287 (main 091691b6), which closed #254.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Settings, Downloads, Keep history: "the number is saved on `Enter` or when the field loses focus, never per arrow step or click of its + and − buttons, which put the focus in the field; `Esc` restores the saved value."
  - D2 same: "a value that would remove downloads now asks first (Confirmation dialogs)"
  - D3 same: "**Keep current setting** closes it and restores the saved value"
  - D4 `FEATURES.md` §F-5.1 Confirmation dialogs, Keep history: "Remove all but the last download from history?"
  - D5 P-101 (Product, answering QA-QB10; its FEATURES and DESIGN sentences land with the fix, issue #380): "While the change waits, the pressed Remove from history keeps the focus, reads \"Removing…\", is marked busy, and can't be pressed again. Keep current setting is off."; "Every confirmation in Bitwire takes no key but Esc in its first 250 ms, so the safe button keeps the focus."; "The field shows the number asked about (1). The + or − press that left the field commits what was typed without stepping it."
- Fixtures: FX-SMALL, FX-SIDECAR.
- Preconditions: both downloaded and Completed; Settings → Downloads open; **Items…** chosen and `5`, `Enter` typed, so `history.retention` is `5 items` (nothing asks: two downloads).
- Steps:
  1. Click **+** — wait: 1 s (a save reaches the engine within milliseconds here: step 1's `Tab` and QA-SET-44's `Enter` are both read back inside their 1 s bounds, so 1 s without a change is taken as none).
     - Check 1.1 [D1]: the field shows 6 and the field **Downloads to keep** has the focus; no dialog; `history.retention` is still `5 items`.
     `Tab` — wait: `history.retention` is `6 items`, bound 1 s.
     - Check 1.2 [D1]: it is, and no dialog shows.
  2. Click the field, `Ctrl+A`, type `9`, then `Esc` — wait: 1 s.
     - Check 2.1 [D1]: the field showed 9 before `Esc` and shows 6 after; `history.retention` is `6 items`.
  3. `Ctrl+A`, type `1`, then `Enter` and `Tab` with nothing between — wait: 1.5 s.
     - Check 3.1 [D2, D4]: one dialog, titled "Remove all but the last download from history?"; `history.retention` is still `6 items`.
     - Check 3.2 [D5]: the focus is on **Keep current setting**.
  4. **Keep current setting** — wait: the dialog closes, bound 5 s; then 0.5 s.
     - Check 4.1 [D3]: no dialog; the field shows 6; `history.retention` is `6 items`. Recorded: whether the focus is back in the number field (P-101: it returns there).
  5. Click the field, `Ctrl+A`, type `1`, then click **+** — wait: 1.5 s.
     - Check 5.1 [D1, D2, D4]: the click left the field, so the typed 1 is asked about: one dialog with the same title, still open; `history.retention` is still `6 items`.
     - Check 5.2 [D5]: the field behind the question shows 1.
  6. In the guest, hold the engine (`kill -STOP` on `bitwired`). **Remove from history** — wait: 1 s; record the dialog. `Esc` — wait: 1 s; record the dialog. Let the engine run (`kill -CONT`) — wait: the dialog closes, bound 5 s, and `history.retention` is `1 item`, bound 5 s.
     - Check 6.1 [D5]: 1 s after **Remove from history**, with the engine held: the pressed button has the focus, reads "Removing…" and is off; **Keep current setting** is off; after `Esc` the dialog is still open.
     - Check 6.2 [D2]: after the engine runs again the dialog is closed, `history.retention` is `1 item` and one download is listed.
- Goal: nothing is saved by a button, the question is asked once, and a change that is slow to land still lands.
- Not covered: a value the engine refuses after the question is answered (the alert at the top of the question, and a second refusal announced again): no way was found to make the engine refuse a value it had just counted for, from the real window. The arrow keys in the field. Days….

## QA-SET-01: Add a category of my own and have downloads sorted into it

- Journey: make a category for a kind of file and see new downloads land in its folder.
- Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Settings, **Categories**: "The section has two rows, **Built-in categories** and **Your categories**, each listing its setting's categories in their order (F-3.3)"
  - D2 same: "A category shows its name, its first six extensions and how many more, and its folder (or that it is named after the category inside the download folder), with **Edit…** and, for the person's own, **Remove**."
  - D3 same: "**Edit…** and **Add category…** open one sheet, 480 pt wide: **Name**, **Extensions** (a tag list: Enter or a comma adds what was typed, and Enter in the empty field saves the sheet like Enter in the other fields; a leading dot and capitals are dropped and a repeat kept once; a word that is not letters and digits, up to 16, is left out and named under the field), and **Folder** (blank, or a full path, with **Choose…**)."
  - D4 same: "A new category's id is its name's lowercase letters and digits joined by `-`, made unique with `-2`, `-3`, and so on"
  - D5 `FEATURES.md` §F-3.3 Assignment: "A job's category is the first that lists its name's extension (any case; `.tar.gz` is `gz`), the person's categories before the built-in ones, each list in its order."
  - D6 `FEATURES.md` §F-3.3 Folder: "With `storage.sort_by_category` on, a job added with no folder of its own and none from its queue goes to its category's folder"
  - D7 `FEATURES.md` §F-3.3 table: the eight built-in categories with their names and extensions.
- Fixtures: FX-SMALL (`small.bin`); FX-SIDECAR (`file.iso`).
- Preconditions: `storage.sort_by_category` on (Settings → General); `/home/qa/Bins` exists.
- Steps:
  1. Settings → Categories — wait: the section, bound 5 s.
     - Check 1.1 [D1, D7]: **Built-in categories** lists Documents, Archives, Audio, Video, Images, Programs, Disk images, Other, in that order; **Your categories** is empty.
     - Check 1.2 [D2, D7]: Documents shows its first six extensions (pdf, doc, docx, docm, odt, rtf) and "15 more" in the app's wording (recorded); each built-in row has **Edit…** and no **Remove**.
  2. **Add category…** — wait: the sheet, bound 5 s. Name "Raw data"; in Extensions type `.BIN,` then `bin` `Enter` then `a_b` `Enter`; Folder `/home/qa/Bins`.
     - Check 2.1 [D3]: one tag `bin`; `a_b` is left out and named under the field.
  3. **Add** — wait: the sheet closes and the row appears, bound 5 s.
     - Check 3.1 [D2]: **Your categories** lists "Raw data", `bin`, `/home/qa/Bins`, with **Edit…** and **Remove**.
     - Check 3.2 [D4]: `settings.get` `categories.user` holds one entry, id `raw-data`.
  4. Add FX-SMALL and FX-SIDECAR with the add dialog's defaults — wait: both Completed, bound 60 s.
     - Check 4.1 [D5, D6]: `small.bin` is in `/home/qa/Bins` with the fixture's SHA-256; its job's category in the engine is `raw-data`.
     - Check 4.2 [D5, D6, D7]: `file.iso` is in `/home/qa/Downloads/Disk images`.
     - Check 4.3: the sidebar's categories list "Raw data" (`FEATURES.md` §F-5.1 table, Sidebar: "All, states, queues, categories, tags (v1)").
- Goal: the new category exists, and a matching download lands in its folder.
- Keyboard-alone variant: the sheet opened, filled and saved by keyboard; `Enter` in the empty Extensions field saves it [D3].

## QA-SET-02: What the category sheet refuses

- Journey: mistype a category and be told before anything is saved.
- Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Settings, **Categories**: "**Save** (**Add** for a new category) is off while a name or folder is wrong. The window checks what the engine checks, and says it under the field before sending: a name that is not 1 to 64 characters, cannot be a folder's name, or that another category has (as the engine folds it, across both lists), and a folder that is not a full path, which it says as "Enter a full path." and not as a folder that does not exist"
  - D2 same: "An extension another category lists is allowed, as the engine allows it; the field says which categories list it."
  - D3 same, Refused categories: "a folder, "This folder doesn't exist, or Bitwire can't write to it.""
  - D4 same: "the person's with **Add category…**, disabled at 64 with "There can be at most 64.""
- Steps:
  1. **Add category…**; Name `a/b`.
     - Check 1.1 [D1]: a message under Name; **Add** is off. Text recorded.
  2. Name `video` (a built-in name in another case).
     - Check 2.1 [D1]: a message under Name saying another category has it; **Add** is off.
  3. Name "Clips"; Folder `clips`.
     - Check 3.1 [D1]: "Enter a full path." under Folder; **Add** is off.
  4. Folder `/home/qa/NoSuchFolder`; **Add** — wait: the engine's reply, bound 5 s.
     - Check 4.1 [D3]: "This folder doesn't exist, or Bitwire can't write to it." under Folder; the sheet stays open with what was typed; `categories.user` is unchanged.
  5. Folder blank; Extensions `mp4`.
     - Check 5.1 [D2]: the field says Video lists it; **Add** is on.
  6. **Add** — wait: the row, bound 5 s.
     - Check 6.1 [D2]: the row's folder says it is named after the category inside the download folder.
  7. With 64 categories of the person's present (set through the sheet 64 times is not practical: the harness adds 63 more with the sheet's own keyboard path, bound 10 min, or the check is run once per release).
     - Check 7.1 [D4]: **Add category…** is disabled with "There can be at most 64."
- Goal: nothing wrong is saved, and each refusal is said at its field.

## QA-SET-03: Edit a built-in category, remove my own, restore

- Journey: change the built-in categories, then put them back.
- Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Settings, **Categories**: "Built-ins are editable, not deletable; **Restore built-in categories** resets them."
  - D2 `FEATURES.md` §F-5.1 Confirmation dialogs, Remove category: title "Remove {name}?"; "1 download in it will go to the category its name gives it. A category you chose by hand for it is forgotten. A file already saved stays where it is; if it hasn't started and sorting put it in this folder, it goes to the folder of the category it gets." (P-52's text, which FEATURES takes in `fix/remove-category-wording`; main still has the earlier sentence); none: "No downloads are in it."
  - D3 same table, Restore built-in categories: "Restore the built-in categories?"; "Their names, extensions, and folders go back to Bitwire's. Your own categories stay."
  - D4 `FEATURES.md` §F-3.3 When: "A change to the categories leaves jobs in the category they have; a job whose category is removed takes the one the rules give it then."
  - D5 `FEATURES.md` §F-5.1 Settings, **Categories**: "**Remove** reads how many downloads are in the category and asks (below); while it reads, the row is busy ("Counting…") and every **Remove** is off"
- Preconditions: the state QA-SET-01 ends in (sorting on, category "Raw data" with `small.bin` in it, `file.iso` in Disk images), set up through the window; Settings is closed with `Alt+F4` before the downloads and opened again after, as `Ctrl+,` does not bring an open Settings window forward on GNOME Wayland (QA-QB4).
- Steps:
  1. **Edit…** on Disk images; rename to "Images of disks"; **Save** — wait: the row, bound 5 s.
     - Check 1.1 [D1]: the row reads "Images of disks"; the completed `file.iso` job still reads that category (its id is unchanged) and its file has not moved [D4].
  2. **Remove** on "Raw data" — wait: the dialog, bound 10 s.
     - Check 2.1 [D2]: title "Remove Raw data?", the one-download text exactly, buttons as the table gives (recorded); the safe choice has focus (DESIGN confirmation rules).
  3. Confirm — wait: the row is gone, bound 5 s.
     - Check 3.1 [D2, D4]: `small.bin`'s job is in `other`; 3 s later its file is still in `/home/qa/Bins` with the same SHA-256 and no `small.bin` is anywhere else ("A finished job takes a new category, and no other change.", F-3.3). Changed 2026-12-24: the check first asked for the file in `/home/qa/Downloads/Other`, as the dialog then said; P-52 (QA-QB5) ruled that a saved file never moves and gave the dialog new words.
  4. **Restore built-in categories** — wait: the dialog, bound 5 s.
     - Check 4.1 [D3]: the title and text exactly.
  5. **Restore** — wait: the row, bound 5 s.
     - Check 5.1 [D1, D3]: the row reads "Disk images" again.
- Goal: built-ins can be changed and restored; removing a category loses no file.

## QA-SET-46: Categories: the Remove and Restore questions while the engine is asked, and a refusal shown in the question

- Platform: Linux. Criticality C2. Added 2026-12-25 by QA B for #424 (fixes #290).
- Documentation:
  - D1 #424: "In Settings → Categories, the Remove and Restore questions stay open while the engine is asked: Keep is off and Esc does nothing. A refusal that comes back is shown in the question and Keep works again. Pressing Remove or Restore again clears the old refusal first, so a repeated refusal is a new alert."
  - D2 `FEATURES.md` §F-5.1 Settings, Categories: "A removal the engine refuses keeps its dialog open and says in it, as an alert, "{name} was not removed." and the same sentence about the category the engine named."
  - D3 P-101(a), as issue #428 quotes it: after a refusal the focus is on **Keep**.
- Steps:
  1. Settings → Categories; add "Raw data" (bin). Press **Remove** on its row — wait: the question. Hold the engine in the guest (`kill -STOP` on its pid) and press **Remove**; 1 s later read the question; press `Esc`, click the window's corner outside the dialog, press the button again; 1 s later read it again. Let the engine run (`kill -CONT`).
     - Check 1.1 [D1]: one question is open throughout, with **Keep** and **Remove** off.
     - Check 1.2 [D1]: within 10 s it closes, Raw data is gone, and `categories.user` is empty.
  2. Press **Restore built-in categories** — wait: the question. The same, with **Restore**.
     - Check 2.1 [D1]: as 1.1.
     - Check 2.2 [D1]: within 10 s it closes and the built-in categories have Bitwire's names.
  3. In the guest make `/home/qa/Films-gone`; add "Films" (mkv) with that folder, and "Raw data" (bin); remove the folder in the guest. Press **Remove** on Raw data, then **Remove** in the question — wait: an alert in it, bound 10 s; 1 s later read it.
     - Check 3.1 [D1, D2]: the question is open and says "Raw data was not removed. The folder of Films doesn't exist, or Bitwire can't write to it."; **Keep** and **Remove** are usable.
     - Check 3.2 [D3]: the focus is on **Keep** (issue #428).
     - Press **Remove** again — wait: the alert; then **Keep**.
     - Check 3.3 [D1, D2]: the same refusal shows again; **Keep** closes the question; Films and Raw data are both still listed.
- Goal: a change the person confirmed cannot be abandoned half-way, and a refusal is said where they are looking.
- Not covered: a refusal of **Restore built-in categories** (the window checks the names first; it needs a second client changing the list in between); the section's **Restore defaults**, which closes before the engine answers (issue #454).

## QA-SET-10: Download through a manual proxy

- Journey: tell Bitwire to use a proxy and check that it does.
- Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Settings, **Proxies** table: "Mode | Radio: System, Manual, None | System | `proxy.mode`"; "Type, host, port | Select (HTTP, HTTPS, SOCKS5), text, number; Manual only"; "Username, password | Text, password; stored via `CredentialPort` | — | keychain"; "Resolve DNS through proxy | Switch, SOCKS5 only | On | `proxy.remote_dns`"; "Bypass | Text area, one host per line | Empty | `proxy.bypass`"; "**Test proxy** | Button; result as an inline alert under it: success ("Connected in 84 ms") or error with the reason"
  - D2 `FEATURES.md` §F-2.5: "Manual HTTP/HTTPS/SOCKS5 with remote DNS; Basic and Digest proxy authentication."; "Per-host bypass list"; "Credentials in OS keychain."
  - D3 `FEATURES.md` §F-2.5 Accept: "downloads complete through HTTP CONNECT, SOCKS5, and a PAC-selected proxy; with SOCKS5 remote DNS the client host issues no DNS query for the target."
- Fixtures: FX-SMALL; two proxies the harness runs on the host beside the fixture server, reached by the guest only at `10.0.2.101:3128` (HTTP, Basic sign-in `qa-proxy` / a generated password) and `10.0.2.101:1080` (SOCKS5), each logging every request; the fixture server also answers to the name `files.qa.test`, which only the proxies resolve.
- Steps:
  1. Settings → Proxies — wait: the section, bound 5 s.
     - Check 1.1 [D1]: Mode is System; Type, host and port are absent or disabled until Manual is chosen.
  2. Mode Manual; Type HTTP; host `10.0.2.101`; port `3128`; the sign-in; **Test proxy** — wait: the alert, bound 15 s.
     - Check 2.1 [D1]: a success alert under the button, "Connected in {n} ms".
     - Check 2.2 [D2]: the password is nowhere in `settings.get`, the config file, the database or the logs (searched as bytes).
  3. Add FX-SMALL — wait: Completed, bound 60 s.
     - Check 3.1 [D3]: the proxy's log has the request; the fixture server's log shows it came from the proxy; the connection capture has no connection from the guest to `10.0.2.100`; the file has the fixture's SHA-256.
  4. Type SOCKS5, port `1080`, **Resolve DNS through proxy** on; add `http://files.qa.test:8080/files/small.bin` — wait: Completed, bound 60 s.
     - Check 4.1 [D3]: completed through the SOCKS5 proxy; the capture has no DNS query for `files.qa.test` from the guest.
  5. Bypass: `10.0.2.100`; add FX-SMALL again (**Add again**) — wait: Completed, bound 60 s.
     - Check 5.1 [D2]: the fixture server's log shows a direct connection; the proxies' logs have none for it.
  6. Port `9` (nothing listens); **Test proxy** — wait: the alert, bound 30 s.
     - Check 6.1 [D1]: an error alert with the reason; the previous result is replaced.
  7. Mode None; add FX-SMALL again — wait: Completed, bound 60 s.
     - Check 7.1 [D1]: direct.
- Goal: with a manual proxy set, downloads go through it and nowhere else.
- Not in this scenario: System mode with PAC (needs the desktop portal's proxy settings in the VM; its own scenario, QA-SET-11, written when Proxies lands), HTTPS-type proxies and Digest sign-in (QA-SET-12).

## QA-SET-20: Browser integration section

- Journey: see which browsers Bitwire can work with and connect one.
- Tier: MVP.
- Documentation: D1 `FEATURES.md` §F-5.1 Settings, **Browser integration**: "*Show the add dialog for captured downloads* (select: Always, Only when needed, Never; default Only when needed; client). Then one row per detected browser with icon, name, status (Installed, Not installed, Needs repair), and **Install** (opens the store page) or **Repair** (as `bitwire integrate browser`). Then *Capture downloads larger than* (number and unit, `capture.min_size`, 1 MiB) and *Site rules*: a list of sites set to Always or Never capture, with **Add** and **Remove**."
- Steps and checks are written with the browser extension scenarios (QA-EXT), from `FEATURES.md` §F-1.4, when Lead B names the PR that builds it: the section's defaults, a detected browser's row and status, **Repair** rewriting a broken native-host manifest, and a site rule changing what is captured.

## QA-SET-30: Plugins section

- Tier: v0.2 (`FEATURES.md` §F-5.1 Settings: "**Plugins** (v0.2; Browse v0.3)"). NOT BUILT for the MVP by tier; scenarios are written when the tier is reached or when main says the section is current.
- 2026-12-25: #250 put the section on main ahead of its tier. QA-SET-31 below covers what a person can reach with no plugin package. The rest of the section (the install review, a plugin's states in the list, turning one on and off, removing one, the permissions sheet, a plugin's settings tab) is NOT REACHABLE BY A PERSON: no sample package exists and one cannot be made without writing code (#417).

## QA-SET-31: Settings → Plugins with nothing installed

- Platform: Linux. Criticality C2. Added 2026-12-25 by QA B for #250.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Settings, Plugins: "**Install from file…**, which offers only `.bwx` files, installs nothing by itself: it reads the chosen package with `plugin.inspect` and opens the install review … A package Bitwire can't read shows "Couldn't install {file}: {reason}" under **Install from file…**".
  - D2 `apps/ui/src/plugins/settings/PluginList.tsx` (#250): with no plugin the list says "No plugins installed." (FEATURES gives no sentence for the empty list).
  - D3 `FEATURES.md` §F-5.1 Engine connection: "Engine stopped mid-session | … Restart after 1 s, 2 s, 4 s".
- Steps:
  1. Open Settings and choose **Plugins** — wait: the list, bound 15 s.
     - Check 1.1 [D1, D2]: **Install from file…** shows, and the list reads "No plugins installed."
  2. Click **Install from file…**; 4 s later read the section and take a picture of the screen (while the system's picker is open the window answers no WebDriver screenshot). Press `Esc`.
     - Check 2.1 [D1]: the button was busy while the picker was open; after `Esc` it is usable, with no alert, no plugin and no dialog. The picker and the file type it offers ("Bitwire plugin") are read from the picture.
  3. In the guest, make `~/Downloads/notes.bwx` holding the text "not a package". Click **Install from file…**; press `Ctrl+L` (the picker's location field), type the file's path, press `Enter` — wait: an alert under the button, bound 15 s.
     - Check 3.1 [D1]: it starts "Couldn't install notes.bwx: "; no review opens and nothing is installed. The reason's words are recorded (#444).
  4. End the engine with `pkill -x bitwired`; read the section each second for 6 s; wait, bound 60 s, until the list shows again.
     - Check 4.1 [D3]: it does, Settings left open, and one engine runs whose pid is not the ended one's.
- Goal: with nothing installed, the section says so, offers the one way to install, refuses a file that is no package in words, and survives the engine ending.
- Not covered: `plugins.allow_sideload` false (the button hidden); everything that needs a package (#417).
