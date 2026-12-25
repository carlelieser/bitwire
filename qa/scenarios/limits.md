# Speed limits

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Teardown: revert the VM
to `qa-base`.

## QA-LIM-01: Set the speed limit from the status bar and the tray, and see it hold

- Journey: slow Bitwire down from the status bar or the tray while a
  download runs, and trust that the cap is the rate the download gets.
- Criticality: C2. Tier: MVP.
- Documentation (all `docs/FEATURES.md` unless named):
  - D1 §F-5.1 Status bar: "The control reads \"Speed limit: 5 MB/s\" or
    \"Speed limit: Unlimited\""; ARCHITECTURE §12.4 Configuration,
    `limits.download`: default "unlimited"
  - D2 §F-5.1 Status bar: "Clicking the speed limit control opens a popover
    with **Unlimited**, the presets from Settings → Limits, and a custom
    value"; "The popover lists **Unlimited** and the presets as one choice
    among several, the one in effect checked, with the arrow keys moving
    between them"; §F-5.1 Settings, Limits, Presets: default "1, 5, 10 MB/s"
  - D3 §F-5.1 Status bar: "A choice closes the popover."; "the change
    applies within 1 s (F-2.4)"; "The control follows `engine.limits`."
  - D4 §F-5.1 Status bar: "below them a **Custom** field takes a number and
    KB/s or MB/s, as the tray's **Custom…** window does, and **Set limit**
    (or Enter) applies it."; §F-2.4: "A rate is shown in the largest of
    GB/s, MB/s, KB/s that holds it, to one decimal, none shown for a whole
    number: \"5 MB/s\", \"1.5 MB/s\""
  - D5 §F-5.1 Status bar: "when it refuses the custom value, the popover
    stays open and the reason shows under the field"; §F-5.1 Settings,
    Limits, Refused speed limits, `outOfRange`: "Enter a speed from {min}
    to {max}."; §F-2.4: "A limit is per second, 1 KB/s to 100 GB/s."
  - D6 §F-2.4, Accept: "with a 10 MB/s global cap, measured rate over 30 s
    is within ±3%; a changed limit takes effect within 1 s."
  - D7 §F-5.1 Tray and menu bar, Speed limit: "**Speed limit ▸**:
    **Unlimited**, the presets from Settings → Limits, **Custom…** (small
    window with a number field and KB/s or MB/s); the active choice is
    checked."; "A choice calls `engine.setLimits`"; "The menu follows
    `engine.limits`"; P-123: "at once" is when `engine.limits` arrives,
    within 100 ms, as the status bar; two limits are never checked
    together, even briefly
  - D8 §F-5.1 Tray and menu bar, Speed limit: "**Custom…** opens a window
    of its own, 360 pt wide and 230 pt high, in front, one at a time. It
    holds a number field, taking decimals, and a KB/s or MB/s choice,
    starting from the limit in effect; **Set limit** or Enter applies it
    and closes the window"; "**Custom…** is the one checked while the
    limit in effect is none of the presets."
  - D9 §F-5.1 Status bar: "is disabled while the engine is away"
  - D10 §F-5.2: "`bitwire limit 10M              # global`"
  - D11 §5 Settings: "The scheduler is not built yet"
  - D12 PM, for PR #513: QA drives the real app on screen; a step the real
    tray menu could not be opened for is scored not verified on screen
- Preconditions: `qa-base`; a new data folder; the app launched.
- Fixtures: FX-LARGE.
- Method: clicks on the window's elements go through WebDriver; typing,
  Enter, Esc and the arrow keys are the hypervisor's real keyboard. Each
  tray step first opens the real menu with one right click on Bitwire's
  icon and the Speed limit submenu with a click on its row, and clicks
  the real row; GNOME is known to have opened it when it sends the app
  `AboutToShow` or an "opened" event within 2 s. When it does not, the
  step chooses the item with the `Event` "clicked" message a click sends
  and says it is not verified on screen (check 3.6). Whether or not it
  opened, the menu is read over D-Bus (`com.canonical.dbusmenu`
  `GetLayout`) for the timing, about every 85–100 ms. A rate is the
  difference of two engine readings of the job's bytes, each timed at the
  middle of its call, over the window named.
- Steps:
  1. Read the status bar's speed limit control.
     - Check 1.1 [D1]: it reads `Speed limit: Unlimited` and can be used.
  2. Click the control. Read the choices; focus Unlimited and press Down;
     wait up to 2 s for focus to move.
     - Check 1.2 [D2]: the choices are Unlimited, 1 MB/s, 5 MB/s, 10 MB/s;
       only Unlimited is checked; focus moves to 1 MB/s.
  3. Click 5 MB/s.
     - Check 1.3 [D3]: the popover closes; the control reads
       `Speed limit: 5 MB/s` within 1 s; the engine's `limits.download` is
       5 MB.
  4. Open the popover, type `1.5` in Custom (unit MB/s), press Enter; open
     it again.
     - Check 1.4 [D4]: the control reads `Speed limit: 1.5 MB/s` within
       1 s; the popover closed; reopened, no choice is checked.
  5. Type `200000` in Custom (MB/s), press Enter; then Esc.
     - Check 1.5 [D5]: the popover stays open; under the field `Enter a
       speed from 1 KB/s to 100 GB/s.`; the field is marked invalid; the
       limit is still 1.5 MB/s.
  6. Choose Unlimited; add FX-LARGE in the add dialog; wait for the engine
     to say `active`, bound 10 s; wait 3 s; measure 5 s. If that is at
     least 10.3 MB/s, choose 10 MB/s, wait 2 s, and measure 30 s.
     - Check 2.1 [D6]: the rate is 9.7–10.3 MB/s. BLOCKED (environment)
       when the guest's link carries less than 10.3 MB/s unlimited, which
       it does on the arm64 QEMU guest: the fixtures reach it through a
       `guestfwd` to `nc`.
  7. Type `2` in Custom (MB/s), press Enter; wait 2 s; measure 30 s.
     - Check 2.2 [D6, at a cap the link can carry]: the control reads
       `Speed limit: 2 MB/s` within 1 s; the rate is 1.94–2.06 MB/s.
  8. Open the popover and click 1 MB/s; from 1 s after the click, measure
     10 s.
     - Check 2.3 [D6, D3]: the control reads `Speed limit: 1 MB/s` within
       1 s; the rate is 0.97–1.03 MB/s.
  9. Open the tray menu and its Speed limit submenu; picture it; choose
     10 MB/s; reopen and picture it.
     - Check 3.1 [D7]: the Speed limit submenu lists Unlimited, 1 MB/s,
       5 MB/s, 10 MB/s, Custom…; only 1 MB/s is checked.
     - Check 3.2 [D7, D3]: the status bar reads `Speed limit: 10 MB/s`
       within 1 s of the click; the tray menu, read from the click for
       2 s, has only 10 MB/s checked within 100 ms of it and never two
       checked after that; two before it are accepted (P-123 as P-133
       amends it). When the first reading already has only 10 MB/s but
       ends after 100 ms and none shows two, the check is UNCLEAR: one
       read takes about 85 ms, so a settle inside 100 ms cannot be told.
  10. Choose Custom… in the tray; in its window type `2.5`, press Enter;
      reopen and picture the menu.
      - Check 3.3 [D8]: a window opens whose page is 360 × 230, holding
        `10` and MB/s; Enter closes it; the status bar reads
        `Speed limit: 2.5 MB/s` within 1 s; the tray menu, read from the
        status bar's change for 2 s, has only Custom… checked within
        100 ms and never two checked (a change from elsewhere, P-133).
        GNOME closes the menu at any click or key outside it, so it is
        pictured after, not during.
  10a. Open the submenu and picture it; run `bitwire limit 5M`; picture
       the open menu at once and again; close it.
      - Check 3.4 [D7, D10]: the status bar reads `Speed limit: 5 MB/s`
        within 1 s of the command's return; the menu, read from then for
        2 s, has only 5 MB/s checked within 100 ms and never two checked.
      - Check 3.5 [D11]: a limit changed by a schedule never shows two
        checked. NOT BUILT while the scheduler is not built.
      - Check 3.6 [D7, D12]: at 3.1 to 3.4 the real menu opened with one
        right click, and the pictures show the checked item.
  11. Kill the engine (`kill -KILL`); read the control while the
      engine-stopped banner shows, bound 2 s.
      - Check 4.1 [D9]: the control is disabled.
- Goal: every check passes.
- Not covered: the Custom… window's place and
  whether it is in front; the 10 MB/s figure itself on a guest whose link
  is slower than that; per-queue and per-job limits; upload limits.
