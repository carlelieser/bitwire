# Bitwire design system

Status: draft v1. The visual source of truth for every client built on the
shared front end (desktop, web UI, mobile, browser extension). The component
layer in `apps/ui` (ADR-0012) generates CSS custom properties from the tokens
in [§3](#3-tokens) and follows the rules in [§2](#2-brand-book); no component
hard-codes a value.

## Contents

1. [Overview](#1-overview)
2. [Brand book](#2-brand-book)
3. [Tokens](#3-tokens)
4. [Component guidelines](#4-component-guidelines)

## 1. Overview

Bitwire is a download manager people leave running for hours. The interface is a dense, quiet instrument panel: neutral surfaces, one cyan accent that means *transfer*, and numbers that never jitter. Build with the tokens below through Bitwire's own component layer on Kobalte (ADR-0012); screens never import Kobalte or set raw values.

## 2. Brand book

### Content fundamentals

- Write in sentence case everywhere: buttons, titles, menu items, column headers ("Add download", not "Add Download").
- Address the person as "you" only when needed; Bitwire speaks as "Bitwire" in errors: "Bitwire can't write to this folder."
- Say what happened, then what to do, in one or two sentences: "The link no longer works." + **Update link…**. Never blame the person, never apologize, never use exclamation marks or emoji.
- Name things by what people see, not engine terms: "Downloading", not `Active`; "Turned off after repeated errors", not "fault threshold".
- Buttons are verbs that say the outcome: **Download**, **Keep**, **Remove**, **Restart engine**. A destructive confirmation never uses OK/Cancel.
- In a confirmation of a change that removes or replaces something, the safe button says what stays (**Keep**, **Keep current setting**), never **Cancel**, and the title names what would be removed, never starting with the safe button's verb. **Cancel** is for a dialog, sheet, or form whose closing changes nothing.
- A confirmation takes no key but `Esc` in its first 250 ms, so a key typed ahead never moves off or presses its safe button.
- A confirmation whose change the engine must accept stays open until it answers: the pressed button reads its verb with "…" and can't be pressed again, and a refusal shows in the dialog.
- Numbers: sizes and speeds with one decimal ("4.4 GB", "24.3 MB/s"), ETAs coarse ("3 min", "1 h 12 min", "<1 min"). Use "—" for unknown, never "0" or "N/A".
- A message with a count takes the form that count needs in the system's language, by that language's plural rules: in English, the singular for exactly 1 and the plural for any other number ("1 download", "0 downloads", "3 downloads"), never "download(s)". When a table gives only a `{n}` form, its singular follows this rule, and each count in a message takes its own form.
- Every message's component, placement, and wording is specified per screen in FEATURES §5 (F-5.1 *Feedback components*). Use those strings verbatim.

### Language, formats, and direction

- Every string the person reads is a message in the app's catalogue (English in v0.1); counts use the catalogue's plural forms.
- Numbers, sizes, speeds, percentages, dates, times, and durations use the system's regional format; unit symbols (KB/s, MB, GB) stay as they are.
- File names, links, hosts, paths, setting keys, command and key names, checksums, versions, ids, and log lines are never translated or reformatted, and each value put into a sentence is its own direction run, so text in another script never reorders the sentence.
- A value inside a sentence is shown in its own direction run, but text copied from Bitwire never carries direction marks.
- In a right-to-left language the window mirrors: sidebar on the right, detail pane on the left, columns and text from the right, direction icons reversed, dialog buttons in the system's RTL order, progress and the segment map filling from the right, shortcut hints on the left. Values keep their own direction; icons that show a thing, not a direction, don't mirror.
- Labels, buttons, headings, and messages hold text 40% longer than English without clipping; only names, paths, links, and hosts are cut, in the middle, with the whole value in a tooltip.
- Two development-only test locales, a 40%-longer bracketed pseudo-locale and a right-to-left one, verify NFR-C4 by screenshots of the main window, the add dialog, Settings, the palette, the detail pane, and a confirmation: no English left, nothing clipped.
- Built so far: the catalogue, both test locales, and the Start failed screen. Until every screen is extracted, the other screens' text is written in their code, only some numbers and times follow the system's format, values in their sentences are not set apart by direction, and a stylesheet that still uses a physical left or right does not mirror.

### Visual foundations

#### Color

- Ground the window in `surface-0` (sidebar, status bar) and put content on `surface-1` (job list, detail pane, sheets). Use `surface-2` for hover, list headers, and field fills; `surface-selected` for selection.
- Set text in `ink`; secondary values in `ink-muted`; disabled in `ink-disabled`. All text pairs meet 4.5:1 on every surface in both themes.
- `accent` is the only hue in a resting screen. It means *transfer and primary action*: progress fills, completed segments, the primary button, focus rings, the selected switch. Never use it for decoration or for a second meaning.
- Status color always comes with a word or icon. `danger` = failed or destructive; `warning` = needs attention but still works. There is no green: Completed reads by its label and check icon, and success is never told apart from failure by hue.
- Alerts use the `-subtle` grounds with their matching text color: `danger` on `danger-subtle`, `warning` on `warning-subtle`, `accent-ink` on `accent-subtle`.
- Put text on `accent` only in `on-accent`, on `danger` only in `on-danger` (dark theme fills are light, so their text is dark).
- Dim behind sheets and dialogs with `scrim`.

#### Type

- One family for the interface: IBM Plex Sans (`sans`); IBM Plex Mono (`mono`) only for a machine string that stands alone as a value: checksums, the link, user agent, and referrer in the Request tab, logs, access codes, and the fields of the job editor that take them. A header or cookie name inside a sentence ("1 header saved: Authorization.") is set in `sans` with the sentence.
- The base is `body` at 13px, the desktop norm; buttons and tabs use `label`. Use `heading` for the view title and the detail pane name, `title` for sheets and dialogs, `display` only in the welcome flow.
- Every changing number (size, progress, speed, ETA, counts) sets `font-variant-numeric: tabular-nums` so columns do not jitter at 4 Hz.
- Truncate file names in the middle to keep the extension; never wrap a row.

#### Spacing, density, layout

- Spacing is a 4px scale, `space-1` to `space-6`. Pane and sheet padding is `space-4`; form fields stack at `space-3`; sections at `space-5`.
- Two densities change only row height: `row-comfortable` (36px) and `row-compact` (28px). Controls stay `control-height` in both.
- Default layout: sidebar `sidebar-width`, job list fills, detail pane `detail-pane-width`, status bar `status-bar-height`. Panes are divided by a `border` hairline, never by shadow. The sidebar keeps `sidebar-width`: it neither resizes nor collapses. When the window can't fit the sidebar, a 300 px list and the pane's width, the pane narrows to fit; nothing is ever cut off.

#### Shape and elevation

- Radii are small and precise: `radius-sm` for controls and segment cells, `radius-md` for popovers, toasts, alerts, `radius-lg` for sheets and dialogs, `radius-full` for progress bars, switches, badges.
- Only floating surfaces cast shadows: `shadow-popover` for menus, popovers, toasts; `shadow-dialog` for sheets, dialogs, the palette. Panes and rows are flat.

#### States

- Hover: `surface-2` behind rows and ghost buttons; primary buttons darken to `accent-hover`.
- Focus: a 2px solid `focus-ring` at 2px offset on every focusable element, shown for keyboard focus (`:focus-visible`). It holds at least 3:1 on every surface in both themes. When an element that has the focus goes away, the focus moves to the element the person was last on outside it, if that is still there, else to the main region of the window, or to a small window's first field: never to the page.
- Input methods: a key pressed while an input method composes, including the `Enter` that commits it (Safari delivers it with key code 229), belongs to the method. No field acts on it: not to add, apply, send, or step.
- Disabled: `ink-disabled` text, no hover, `border` instead of `border-control`. Prefer hiding actions that do not apply (F-5.1 context menu rule) over disabling them.
- Selected rows: `surface-selected`, text stays `ink`.

#### Motion

- Motion confirms, never decorates. Hover and press: 120 ms ease-out. Popovers, menus, toasts: 150 ms fade and 4px rise. Sheets and dialogs: 200 ms fade and scale from 98%.
- Progress bars ease their width over 250 ms linear, matching the 4 Hz refresh. Rows never animate position.
- With `prefers-reduced-motion: reduce`, drop every transform and the indeterminate progress animation; show the indeterminate bar as static stripes.

### Iconography

- Use Lucide (`lucide-solid`) outline icons at `icon` size (16px) with a 1.75 stroke, colored with the text they sit beside. 20px only in empty states and the welcome flow.
- One icon per meaning across the app: pause, play (resume), rotate-ccw (retry), check (completed), circle-alert (failed), clock (queued), hourglass (waiting), folder-open (reveal), copy, ellipsis (⋯).
- Categories: file-text (Documents), archive (Archives), music (Audio), film (Video), image (Images), app-window (Programs), disc-3 (Disk images), file (Other), and folder for each category the person made.
- Icons never stand alone for state: the state label is always beside them, and icon-only buttons carry an accessible name and a tooltip.
- There is no Bitwire logo yet. Set the name in `sans` at weight 600 wherever a mark would go, and do not draw one.

## 3. Tokens

Token names become CSS custom properties (`--surface-1`, `--space-4`);
`→ name` is an alias of another token. Every text pair noted below meets
4.5:1 in both themes; `border-control`, `accent`, and `focus-ring` meet 3:1
on every surface.

### 3.1 Color

| Token | Light | Dark | Usage |
| --- | --- | --- | --- |
| `surface-0` | `#f4f5f4` | `#0e1112` | Window ground: sidebar, status bar, settings section list. |
| `surface-1` | `#ffffff` | `#151a1b` | Content ground: job list, detail pane, sheets, dialogs, popovers, toasts. |
| `surface-2` | `#ebedeb` | `#1b2123` | Hovered rows, list header, input fills, segment-map cells not yet downloaded. |
| `surface-selected` | `#dcecf1` | `#123843` | Selected rows and the selected sidebar item. |
| `border` | `#dadfdc` | `#283033` | Hairline dividers between panes, rows, and sections. Decorative: never the only boundary of a control. |
| `border-control` | `#7a827d` | `#66717a` | Borders of text fields, checkboxes, switches, segmented controls. At least 3:1 on surface-0, surface-1, and surface-2. |
| `ink` | `#141817` | `#e7ecea` | Primary text and icons on every surface and on surface-selected. |
| `ink-muted` | `#575f5b` | `#9aa4a1` | Secondary text: column values like Added, second lines, captions, field messages of severity info. At least 4.5:1 on every surface and on surface-selected. |
| `ink-disabled` | `#9aa19d` | `#58625f` | Disabled labels and icons only; exempt from contrast minimums. |
| `accent` | `#0a6782` | `#5cc6e0` | Primary buttons, progress fills, completed segments, the switch's on track, focus rings. At least 3:1 on every surface. |
| `accent-hover` | `#08566d` | `#84d6ea` | Primary button hover and pressed fill. |
| `on-accent` | `#ffffff` | `#06262e` | Text and icons on accent fills. |
| `accent-subtle` | `#dcecf1` | `#123843` | Progress tracks, info inline alerts, the active filter chip. |
| `accent-ink` | `#0a5f78` | `#7fd3e8` | Links and info-severity text on every surface and on accent-subtle. |
| `danger` | `#b3261e` | `#ff8a7a` | Failed state text and icons, error field messages, destructive button fill, failed segments. Always paired with a word or icon. |
| `on-danger` | `#ffffff` | `#3a0b06` | Text on danger fills (destructive buttons). |
| `danger-subtle` | `#fbe9e7` | `#3a1713` | Error inline alert ground; danger text reads on it. |
| `warning` | `#8a5300` | `#f2b04a` | Warning text and icons: Paused with a reason, disk space, unverified plugins. |
| `warning-subtle` | `#fcefd6` | `#33250c` | Warning inline alert ground; warning text reads on it. |
| `focus-ring` | → `accent` | → `accent` | 2px solid ring at 2px offset on every focusable control. |
| `progress-track` | → `accent-subtle` | → `accent-subtle` | Unfilled part of progress bars. |
| `segment-done` | → `accent` | → `accent` | Segment map: completed blocks. |
| `segment-active` | `#0a678266` | `#5cc6e066` | Segment map: blocks in flight (accent at 40%). |
| `segment-missing` | → `surface-2` | → `surface-2` | Segment map: blocks not yet downloaded. |
| `segment-failed` | → `danger` | → `danger` | Segment map: blocks that failed chunk verification. |
| `scrim` | `#14181766` | `#000000a6` | Dims the window behind sheets, dialogs, and the command palette. |

### 3.2 Type

| Family | Stack |
| --- | --- |
| `sans` | `"IBM Plex Sans", system-ui, sans-serif` |
| `mono` | `"IBM Plex Mono", ui-monospace, monospace` |

Both families are IBM Plex (SIL Open Font License) and ship bundled with
the app; the web UI serves the same files.

| Style | Family | Size / line | Weight | Usage |
| --- | --- | --- | --- | --- |
| `display` | `sans` | 28px / 34px, -0.01em | 600 | Welcome flow step titles only. |
| `title` | `sans` | 18px / 24px | 600 | Sheet, dialog, and settings section titles. |
| `heading` | `sans` | 14px / 20px | 600 | View title, detail pane file name, group headings. |
| `body` | `sans` | 13px / 20px | 400 | Default UI text: rows, fields, menus, alerts, toasts. |
| `label` | `sans` | 13px / 20px | 500 | Buttons, tabs, sidebar items, column headers. |
| `caption` | `sans` | 12px / 16px | 400 | Field messages, row second lines, counts, tooltips. |
| `mono` | `mono` | 12px / 18px | 400 | A machine string that stands alone as a value: checksums, the link, user agent, and referrer in the Request tab, log lines, access codes, the job editor's fields for them. Not a name inside a sentence. |

### 3.3 Spacing

| Token | Value | Usage |
| --- | --- | --- |
| `space-1` | `4px` | Icon-to-label gap, segment-map gap, chip padding. |
| `space-2` | `8px` | Row cell padding, gap between related controls. |
| `space-3` | `12px` | Field-to-field gap in forms, list header padding. |
| `space-4` | `16px` | Pane and sheet padding, toast padding. |
| `space-5` | `24px` | Gap between form sections, dialog padding. |
| `space-6` | `32px` | Welcome flow and empty state padding. |

### 3.4 Radius

| Token | Value | Usage |
| --- | --- | --- |
| `radius-sm` | `4px` | Buttons, fields, checkboxes, chips, segment cells, row selection. |
| `radius-md` | `6px` | Popovers, menus, toasts, inline alerts, cards in Browse. |
| `radius-lg` | `10px` | Sheets, dialogs, the command palette, the settings window panels. |
| `radius-full` | `9999px` | Progress bars, switches, badges, the status dot. |

### 3.5 Shadow

| Token | Light | Dark | Usage |
| --- | --- | --- | --- |
| `shadow-popover` | `0 4px 16px rgba(20,24,23,0.12), 0 0 0 1px rgba(20,24,23,0.08)` | `0 4px 16px rgba(0,0,0,0.5), 0 0 0 1px rgba(255,255,255,0.08)` | Menus, popovers, toasts, tooltips. |
| `shadow-dialog` | `0 16px 48px rgba(20,24,23,0.20), 0 0 0 1px rgba(20,24,23,0.08)` | `0 16px 48px rgba(0,0,0,0.6), 0 0 0 1px rgba(255,255,255,0.08)` | Sheets, dialogs, the command palette. |

### 3.6 Size

| Token | Value | Usage |
| --- | --- | --- |
| `row-comfortable` | `36px` | Job list row height, comfortable density. |
| `row-compact` | `28px` | Job list row height, compact density. |
| `control-height` | `28px` | Buttons, fields, selects at both densities. |
| `icon` | `16px` | Icons in rows, buttons, menus. |
| `sidebar-width` | `220px` | Sidebar default width. |
| `detail-pane-width` | `360px` | Detail pane default width (300–560; narrower only when the window leaves less, down to what the 800 px minimum window leaves). |
| `status-bar-height` | `24px` | Status bar height. |

## 4. Component guidelines

Kobalte supplies behavior and accessibility; these are the appearance rules
for the components the screens in FEATURES §5 depend on most. Everything
else follows the brand book.

### 4.1 Button

Buttons trigger one action, named by a verb that states the outcome.

- **Primary** (`accent` fill, `on-accent` label): the one action a sheet, dialog, or alert exists for (**Download**, **Save**, **Install**). At most one per surface.
- **Secondary** (`surface-1`, `border-control` border): every other action, including the safe choice in confirmations (**Keep**).
- **Destructive** (`danger` fill, `on-danger` label): the confirming button of a destructive confirmation dialog only (**Remove**, **Delete queue**). Never the default button.
- **Ghost** (no fill, `surface-2` on hover): toolbar and row actions; icon-only ghosts need an accessible name and a tooltip.

The consumer provides the label, an optional leading 16px icon, and `onClick`. Height is `control-height`; label style `label`; radius `radius-sm`. Keyboard focus shows the `focus-ring` at 2px offset. Do not stack two primary buttons; do not use OK/Cancel.

### 4.2 JobRow

One download in the job list: a virtualized table row with the F-5.1 *Job list* columns.

- Height `row-comfortable` or `row-compact`; cells padded `space-2`; a `border` hairline between rows. Hover `surface-2`, selected `surface-selected`.
- Name: 16px file-type icon, then the name truncated in the middle. Size, Speed, ETA right-aligned; every number `tabular-nums`.
- Progress: a 4px `radius-full` bar, `accent` on `progress-track`, then the percentage.
- State: icon plus label, with detail after " · ". `danger` for Failed, `warning` for Paused with a reason; every other state in `ink`.
- Added: `ink-muted`.

The consumer provides the job (name, size, progress, speed, ETA, state and detail, added) and selection state. Do not color a whole row by state; only the State cell carries status color.

### 4.3 Feedback

The four in-app feedback components from F-5.1 *Feedback components*: inline alert, field message, toast, and (by reference) row status. OS notifications are the system's.

- **Inline alert**: `radius-md`, padding `space-2` × `space-3`, 16px icon, text, at most one action as an underlined link-button. Error `danger` on `danger-subtle` with `role="alert"`; warning `warning` on `warning-subtle` and info `accent-ink` on `accent-subtle`, both `role="status"`. Never dismissible; it lasts while its condition holds. Its text is never cut and never widens its surface: a word longer than the line, such as a link the engine's reason quotes, breaks at any character, and text past eight lines scrolls inside the alert, so all of it stays there to read and select, and the action stays beside its first line.
- **Field message**: `caption` style, `space-1` under the field, linked by `aria-describedby`. Error in `danger` with the field's border switched to `danger` and `aria-invalid`, and `role="alert"`, so it is read when it appears and when its words change (info and warning are plain text); where a switch turns on a number and unit, the group carries the `aria-describedby` too, so the message is read from the switch; info in `ink-muted`; warning in `warning`, for a setting that is on but cannot work, without changing the field's border. An info message that appears without the person acting on its field sits in a polite status region, so a screen reader hears it once when it appears or changes. A button that is unavailable stays focusable, is announced as unavailable, and is described by the message that says why.
- **Toast**: `surface-1`, `shadow-popover`, `radius-md`, 320–360px wide, bottom-center of the window, one optional action in `accent-ink`. 5 s, paused on hover or focus; `role="status"`.

The consumer provides the severity, the exact text from the screen's spec, and the action. Do not use a toast for anything about the surface the person is looking at.

### 4.4 SegmentMap

The detail pane's picture of a download's blocks (F-5.1 *Detail pane*, Overview).

- 6 × 6px cells, 1px gaps, filling the pane width, at most 8 rows; each cell an equal byte slice.
- `segment-done`, `segment-active`, `segment-missing`, `segment-failed`. Failed cells always also count in the label.
- One element with `role="img"` and an `aria-label` summary ("211 of 376 blocks complete, 9 in progress, 2 failed"); cells are not focusable. Hover shows the cell's byte range in a tooltip.

The consumer provides the cell states (from `SegmentMap`) and the summary counts. With size unknown, render the text "Shown once the file size is known." instead.

### 4.5 Menu

- Opened from the keyboard (`Shift+F10`, the Menu key, or `Enter` or `Space` on a **⋯** button), a menu focuses its first enabled item. Opened with a pointer (right-click or a click on **⋯**), focus is on the menu and no item is highlighted until the pointer or an arrow key reaches one.
- Closing a menu returns focus to what had it.

### 4.6 Disclosure and secret fields

- **Disclosure**: a ghost-styled `label` button with a 16px chevron (right closed, down open), `aria-expanded` and `aria-controls`, at the left edge of the form; the body stacks at `space-3` under it. Closed, its fields are not in the tab order. A form opens it by itself when a field message inside it must be seen.
- **Key/value list**: rows of two fields and a 16px remove icon button, `space-2` apart, with an **Add header**-style secondary button under the last row. Adding a row focuses its first field; removing one focuses the row that took its place, else the one before, else the add button. Every control has an accessible name that includes the row's number.
- **Secret field**: a field whose value is masked, with `autocomplete="off"`, or `autocomplete="new-password"` when it holds a password or a token: Chromium-based web views (WebView2) ignore `off` on a password input and may fill a saved password into it, while `new-password` keeps them from filling one; and a trailing icon button (Eye, EyeOff) named "Show {field}" or "Hide {field}" with `aria-pressed`. A value the system never reports back is not prefilled: the field shows what is saved as text ("2 cookies saved: session, theme. Values are not shown.") with **Replace…** and **Remove** buttons, and **Keep** or **Keep saved** to undo. Focus moves to the field that appears, or to the button that undoes the choice.
