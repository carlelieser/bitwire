# Removing downloads safely, and the first launch

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Preconditions as in
[add.md](add.md) unless the scenario says otherwise; Teardown: revert the VM
to `qa-base`.

## QA-REM-01: Remove a finished download and keep its file

- Journey: tidy the list without losing the file, and undo it.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Confirmation dialogs: "| Remove (finished) | \"Remove {name} from the list?\" / \"Remove {n} downloads from the list?\" | \"The file stays on disk unless you choose otherwise.\" | \"Move the file to the Trash\" (off) | **Keep** / **Remove** |"
  - D2 same section: "The safe button is the default and answers `Enter` and `Esc`"
  - D3 same section, After confirming: "| Remove, file kept | \"Removed {n} downloads.\" | **Undo** |"
  - D4 same section, Undo: "It brings back every job the toast counts, with its id, state, queue, and place in the queue."
- Fixtures: FX-SMALL.
- Steps:
  1. Add FX-SMALL and let it complete. Select it, press `Delete` — wait: dialog visible, bound 2 s.
     - Check 1.1 [D1]: title "Remove small.bin from the list?", body "The file stays on disk unless you choose otherwise.", checkbox "Move the file to the Trash" unchecked, buttons **Keep** and **Remove**.
  2. Press `Enter` — wait: dialog closed, bound 2 s.
     - Check 2.1 [D2]: the job is still listed (Enter answered **Keep**).
  3. Press `Delete`, then choose **Remove** — wait: toast, bound 2 s.
     - Check 3.1 [D3]: toast exactly "Removed 1 download." (singular per P-22) with **Undo**.
     - Check 3.2: `small.bin` is still in the download folder, SHA-256 unchanged.
  4. Choose **Undo** — wait: the row is back, bound 2 s.
     - Check 4.1 [D4]: the job is back with the same id (`job.get`), state Completed.
- Goal: the file is never touched, and Undo restores the row.
- Keyboard-alone variant: as written, plus `Tab` to **Undo** or `⌘/Ctrl+Z`.

## QA-REM-02: Remove a finished download and send its file to the Trash

- Journey: remove a download and its file, safely recoverable.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Confirmation dialogs: "Files go to the Trash or Recycle Bin, never deleted outright"
  - D2 same section: "| Remove, file to Trash | \"Moved {n} files to the Trash.\" | **Undo** (restores rows and files) |"
  - D3 same section, Undo: "Files moved to the Trash go back to the names they had, on every system"
- Fixtures: FX-SMALL.
- Steps:
  1. Add FX-SMALL, complete it, press `Delete`, check "Move the file to the Trash", choose **Remove** — wait: toast, bound 2 s.
     - Check 1.1 [D2]: toast exactly "Moved 1 file to the Trash." (singular per P-22) with **Undo**.
     - Check 1.2 [D1]: `small.bin` is gone from the folder and present in the guest's Trash / Recycle Bin / freedesktop trash with its SHA-256.
  2. **Undo** — wait: the row is back, bound 5 s.
     - Check 2.1 [D3]: `small.bin` is back at its path with its SHA-256; the Trash no longer holds it.
- Goal: the file is recoverable at every point and comes back with Undo.

## QA-CAN-01: Cancel an unfinished download

- Journey: stop a download the person no longer wants, with a safe default.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Confirmation dialogs: "| Cancel (incomplete) | \"Cancel {name}?\" / \"Cancel {n} downloads?\" | \"{size} downloaded so far.\" | \"Delete downloaded data\" (on) | **Keep downloading** / **Cancel download** |"
  - D2 same section: "The safe button is the default and answers `Enter` and `Esc`"
  - D3 same section, After confirming: "| Cancel | None; partial data is deleted | — |"
- Fixtures: FX-LARGE.
- Steps:
  1. Add FX-LARGE — wait: progress above 10 %, bound 20 s. Select it, press `Delete` — wait: dialog, bound 2 s.
     - Check 1.1 [D1]: title "Cancel large.bin?", body "{size} downloaded so far." with a size in DESIGN's format, checkbox "Delete downloaded data" checked, buttons **Keep downloading** / **Cancel download**.
  2. Press `Esc` — wait: dialog closed, bound 2 s.
     - Check 2.1 [D2]: the download continues (progress increases on the next progress event).
  3. `Delete` again, choose **Cancel download** — wait: the row is gone, bound 5 s.
     - Check 3.1 [D3]: no toast; the part file is gone; nothing at the final path.
- Goal: nothing is cancelled by the safe answer, and cancel leaves no partial data.
- Keyboard-alone variant: as written.

## QA-WEL-01: First launch with Skip setup

- Journey: open Bitwire for the first time and start with the defaults.
- Criticality: C1. Tier: MVP.
- Preconditions: VM at `qa-base` with the app installed and never started (no data folder).
- Documentation:
  - D1 `FEATURES.md` §F-5.1 Welcome flow: "Shown on first launch, before the main window's content. Every step has a default and a **Skip**; **Skip setup** on any step applies the defaults for the remaining steps."
  - D2 same section, Accept: "choosing **Skip setup** on step 1 leaves every setting at the defaults above; the flow does not appear on the second launch."
  - D3 same section: "Finishing lands on the **All** view with its first-run empty state."
  - D4 `FEATURES.md` §F-5.1: "First window is 1200 × 780 pt, centered on the primary display; minimum 880 × 560 pt."
- Steps:
  1. Start the app — wait: the welcome step 1 is visible, bound 10 s.
     - Check 1.1 [D1]: step 1 shows the product name, a one-line description, **Get started**, and **Skip setup**.
     - Check 1.2 [D4]: the window is 1200 × 780 pt (guest's scale applied), centered; its minimum size is 880 × 560 pt (resize attempt below it stops there). In the Linux VM (1440 × 900) GNOME maximizes a window that large, so the check is BLOCKED there as an environment limit until the VM's display is larger.
  2. Choose **Skip setup** — wait: main window content, bound 5 s.
     - Check 2.1 [D3]: the All view with its first-run empty state.
     - Check 2.2 [D2]: `settings.get` shows the download folder is the OS Downloads folder, category sorting off, launch at login off, crash reports (`telemetry.crash_reports`) off. No usage statistics setting is read: FEATURES §F-7.3 says Bitwire collects none and shows no switch for them.
  3. Quit and start the app again — wait: main window, bound 10 s.
     - Check 3.1 [D2]: no welcome flow.
- While F-5.1's Welcome flow carries its status clause (P-68: "This is not built yet: until it is, every launch, the first included, opens on the main window, and Settings → General has no way to run the flow.", carried by #244), checks 1.1 and 3.1 score NOT BUILT when no flow shows. Check 2.1 is still scored, because the clause says the first launch opens on the main window. Check 2.2 is still scored too: the defaults hold without the flow.
- Goal: the person lands in the main window with documented defaults; while the flow is not built (P-68), on the All view's first-run empty state.
- Keyboard-alone variant: `Tab` to **Skip setup**, `Enter`.
