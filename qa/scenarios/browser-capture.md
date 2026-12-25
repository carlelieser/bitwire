# Browser capture: the extension taking a browser's downloads

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Preconditions: VM at a
snapshot with one browser the build's table lists and its Bitwire extension
installed from the build (not from a store), the app installed and started
once; Teardown: revert the VM. Every scenario names its browser; the
acceptance sentence asks for Chrome, Edge and Firefox, so each is run once per
browser the guest can hold.

Not built: FEATURES §F-1.4 says "The extension is not built yet (see
[TODO](TODO.md)): until it is, Bitwire captures nothing from browsers, and
every download stays in the browser." While that sentence stands every check
here is NOT BUILT. They were written on 2026-12-25 from FEATURES alone, ahead
of the capture slices (the first is #477, the capture token), so each must be
read again against the words main then has before it is first scored.

What the snapshot needs, to be settled with the Architect before the first
run: which browser the Linux arm64 guest can hold with no store access
(Firefox from the distribution, and Chromium), and how a build's extension is
loaded into it without a person accepting a browser prompt.

Fixtures, served by the fixture server at `http://10.0.2.100:8080` and reached
from a page it also serves:

- `/pages/links.html`: a page with a plain link to FX-SMALL, a link that redirects to it, a link to FX-CD (`Content-Disposition`), a link to FX-TINY (1,024 bytes, under the threshold), and a form that `POST`s for a file.
- `/pages/login.html`: sets a cookie, and `/private/file.bin`, which answers 403 without that cookie.
- `/pages/many.html`: 3 links ending `.zip` and 20 links to pages.
- `/pages/auth.html`: a link to a file behind HTTP Basic sign-in.

Documentation quoted by several scenarios, all from `FEATURES.md` §F-1.4:

- E1 table, Auto-capture: "Takes over downloads above a size threshold (default 1 MiB) or matching types"
- E2 table, Bypass: "Hold `Alt`/`Option` while clicking to let the browser download; needs the optional site access permission (a content script detects the key). Without it, turn off **Capture downloads** in the popup"
- E3 table, Context menu: ""Download with Bitwire", "Download all links", "Download selected links""
- E4 table, Context preservation: "Cookies, referrer, user agent, and observable request headers passed to the engine"
- E5 table, HTTP authentication: "Credentials typed into the browser's dialog are not visible to extensions; the job fails with `auth_required` and the client prompts once"
- E6 table, Not captured: "`POST` downloads, `blob:`/`data:` URLs; these stay in the browser"
- E7 table, Private windows: "until private downloads are built, the extension leaves every private-window download to the browser, and its popup there says "Bitwire doesn't take downloads from private windows yet, so they stay in the browser.""
- E8 table, Site rules: "Per-site Never/Always capture, stored in the engine (`capture.site_rules`) and shared by every browser"
- E9 table, Fallback: "If engine unreachable, browser downloads normally and a badge warns"
- E10 Accept: "on Chrome, Edge, and Firefox, a plain link, a redirected link, a `Content-Disposition` download, and a download behind a cookie login (test server) each complete via Bitwire with the correct filename; with the engine stopped, the browser completes them itself."
- E11 Capture flow: "the browser's item is cancelled and erased; the app follows *Show the add dialog for captured downloads* and otherwise posts the "Added {name}" OS notification; the badge count increments. If `job.add` fails, the extension restarts the download in the browser, sets the amber badge, and shows a browser notification: "Bitwire couldn't take this download. It's downloading in the browser instead.""
- E12 Extension UI, Accept: "with the engine stopped, the icon shows the amber badge within 5 s and a captured link completes in the browser; setting **Never** for a site in the popup appears in desktop Settings → Browser integration within 1 s; **Download all links** on a page with 3 `.zip` links and 20 page links opens the add dialog with 23 rows, 3 checked."

## QA-EXT-01: A clicked link is taken over and completes in Bitwire

- Journey: click a download in the browser and find it in Bitwire, with the right name.
- Criticality: C1. Tier: MVP.
- Documentation: E1, E10, E11.
- Steps:
  1. In the browser open `/pages/links.html` and click the plain link to FX-SMALL — wait: a job for it in the engine, bound 10 s; then Completed, bound 60 s.
     - Check 1.1 [E10]: the job completes and `~/Downloads/small.bin` has the fixture's SHA-256.
     - Check 1.2 [E11]: the browser's own download list has no entry for it, and no file from the browser is in its download folder.
     - Check 1.3 [E11]: the app followed *Show the add dialog for captured downloads* (default "Only when needed": no dialog) and an "Added small.bin" notification was posted; the toolbar badge showed 1 while it ran.
  2. Click the redirected link.
     - Check 2.1 [E10]: completes via Bitwire as small.bin (renamed per the conflict rule if step 1's file is there), with the fixture's SHA-256.
  3. Click the `Content-Disposition` link.
     - Check 3.1 [E10]: completes via Bitwire as `report été.pdf`.
  4. Click the link to FX-TINY (under 1 MiB, no matching type).
     - Check 4.1 [E1]: the browser downloads it itself; no job is made.
- Goal: a download the person starts in the browser lands in Bitwire once, complete, under the name the server gave.

## QA-EXT-02: A download behind a cookie sign-in

- Journey: sign in on a site in the browser and download a file only signed-in people get.
- Criticality: C1. Tier: MVP.
- Documentation: E4, E10; Welcome tab, step 2: "**Skip** lists the cost: downloads behind a sign-in fail and Alt-click bypass is unavailable."
- Preconditions: as common, with site access allowed for the fixture server.
- Steps:
  1. Open `/pages/login.html` (sets the cookie), then click the link to `/private/file.bin` — wait: Completed, bound 60 s.
     - Check 1.1 [E4, E10]: completes via Bitwire with the fixture's SHA-256; the fixture server's log shows the engine's request carried the cookie, the page as referrer, and the browser's user agent.
  2. From a snapshot where site access was skipped: the same.
     - Check 2.1 [Welcome tab]: the job fails as a refused download (the server's 403), and nothing in Bitwire holds the cookie.
- Goal: what the browser was allowed to fetch, Bitwire fetches, and only with the access the person gave.
- Privacy: after step 1 the cookie's value is searched for, as bytes, in the data folder, the logs and `settings.get`; it may be only where ARCHITECTURE says a job's sealed request options are.

## QA-EXT-03: With Bitwire not running, the browser downloads

- Journey: Bitwire is closed; downloads still work.
- Criticality: C1. Tier: MVP.
- Documentation: E9, E10, E12; Toolbar icon table: "Engine unreachable | Normal | "!" amber | "Bitwire isn't running. Downloads go to the browser.""; Popup alert: ""Bitwire isn't running. Downloads go to the browser until it starts." | **Start Bitwire**".
- Steps:
  1. Quit the app and end the engine. Look at the toolbar icon — wait: the badge, bound 5 s.
     - Check 1.1 [E12]: an amber "!" badge within 5 s, with the tooltip above.
  2. Click the plain link, the redirected link, the `Content-Disposition` link and the cookie-login link.
     - Check 2.1 [E10]: the browser completes each itself, with the right names; no job exists when the engine next starts.
  3. Open the popup.
     - Check 3.1: the alert and **Start Bitwire**. Press it — wait: the engine answers, bound 30 s.
     - Check 3.2: the header reads Connected and the badge clears; the next clicked link is captured.
- Goal: the extension never costs the person a download.

## QA-EXT-04: Letting the browser keep one download, and turning capture off

- Journey: for once, download in the browser.
- Criticality: C2. Tier: MVP.
- Documentation: E2; Popup item 3: "**Capture downloads** switch, on by default, stored in extension storage."; Toolbar icon table: "Capture off | Grey | None | "Bitwire · capture off"".
- Steps:
  1. With site access allowed: hold `Alt` and click the plain link.
     - Check 1.1 [E2]: the browser downloads it; no job is made.
  2. In the popup turn **Capture downloads** off; click the plain link.
     - Check 2.1: the browser downloads it; the icon is grey with the tooltip above.
  3. Restart the browser.
     - Check 3.1: the switch is still off. Turn it on: the next click is captured.
  4. From a snapshot where site access was skipped: hold `Alt` and click.
     - Check 4.1 [E2]: the download is captured (the key cannot be seen), which the welcome tab's **Skip** said.

## QA-EXT-05: Site rules, from the popup and shared with the app

- Journey: never capture from one site, always from another.
- Criticality: C2. Tier: MVP.
- Documentation: E8, E12; Popup item 4; Toolbar icon table: "Site set to Never | Grey | None | "Bitwire · off for {site}""; `FEATURES.md` §F-5.1 Settings, Browser integration: "*Site rules*: a list of sites set to Always or Never capture, with **Add** and **Remove**".
- Steps:
  1. On the fixture server's page open the popup and choose **Never** — wait: the rule in desktop Settings → Browser integration, bound 1 s.
     - Check 1.1 [E12]: it appears within 1 s, and `capture.site_rules` holds it.
     - Check 1.2: the icon is grey with "Bitwire · off for {site}"; a clicked link over the threshold stays in the browser.
  2. Choose **Always**; click the link to FX-TINY (under the threshold).
     - Check 2.1 [E8]: it is captured.
  3. In the app remove the rule (Settings → Browser integration → **Remove**) — wait: the popup's control, bound 5 s.
     - Check 3.1: the popup reads **Default** again.
  4. With a second browser installed: the rule set in one is in force in the other.
     - Check 4.1 [E8]: "shared by every browser".

## QA-EXT-06: The context menu's three items

- Journey: send a link, or many, to Bitwire by right-click.
- Criticality: C2. Tier: MVP.
- Documentation: E3, E12; Context menu table.
- Steps:
  1. Right-click the link to FX-TINY → **Download with Bitwire**.
     - Check 1.1: a job is added (the threshold does not apply to an asked-for download) and completes.
  2. On `/pages/many.html` right-click the page → **Download all links** — wait: the app's add dialog, bound 10 s.
     - Check 2.1 [E12]: 23 rows, the 3 `.zip` rows checked, the rest unchecked.
  3. Select two of the links and right-click → **Download selected links**.
     - Check 3.1: the add dialog has those two rows.
- Not stated: whether a link repeated on the page is one row ("a row per unique `http(s)` link" says so); a page with a repeated link is in the fixture and the count is checked.

## QA-EXT-07: What is not captured

- Criticality: C2. Tier: MVP.
- Documentation: E5, E6, E7.
- Steps:
  1. Submit the `POST` form; click a link made from a `blob:` URL and one from a `data:` URL.
     - Check 1.1 [E6]: each stays in the browser; no job is made.
  2. In a private window (extension allowed there) click the plain link and open the popup.
     - Check 2.1 [E7]: the browser downloads it, and the popup says "Bitwire doesn't take downloads from private windows yet, so they stay in the browser."
  3. On `/pages/auth.html` click the link and type the sign-in into the browser's dialog.
     - Check 3.1 [E5]: the job fails with `auth_required` and the app asks for the sign-in once; given it, the download completes.

## QA-EXT-08: When Bitwire cannot take a download

- Criticality: C2. Tier: MVP.
- Documentation: E11.
- Steps:
  1. Make `job.add` fail for a captured download (the download folder made unwritable in the guest) and click the plain link.
     - Check 1.1 [E11]: the browser downloads it itself; the badge is amber; a browser notification reads "Bitwire couldn't take this download. It's downloading in the browser instead."
- Not reachable until built: which refusals of `job.add` can be made by hand is settled when the slice lands.

## QA-EXT-09: The welcome tab, the popup and the options page

- Journey: install the extension and see that it is connected.
- Criticality: C2. Tier: MVP.
- Documentation: Extension UI: Welcome tab, Popup, Options page, Toolbar icon tables; "Opening the app … goes through the native host's `open` message, never a `bitwire://` navigation".
- Steps:
  1. Install the extension — wait: its welcome tab.
     - Check 1.1: four steps; **Connect** reads "Connected to Bitwire {version}" with the build's version.
     - Check 1.2: **Site access** has the sentence above, **Allow access** and **Skip**; **Skip** lists the cost.
  2. Open the popup with nothing captured.
     - Check 2.1: the header's status, the switch on, **This site** with the page's registrable domain on **Default**, "Downloads you start in this browser appear here.", and **Open Bitwire**; it is 360 px wide and at most 560 px tall.
  3. Capture a download and open the popup; select the job.
     - Check 3.1: it is listed with name and progress, and selecting it brings the app forward with the job selected, with no browser prompt.
  4. Open Options.
     - Check 4.1: the six sections; Connection shows the app, engine and relay versions; Capture shows the minimum size read-only with **Change in Bitwire**, which opens Settings → Browser integration.
  5. With the app uninstalled (binaries moved away): the icon and popup.
     - Check 5.1: red "!" badge, "Bitwire app not found.", and the popup's "The Bitwire app isn't installed or needs repair." with **Get Bitwire**.
- Keyboard-alone variant: the popup and options by `Tab`, arrows, `Space` and `Enter`; focus visible throughout.
