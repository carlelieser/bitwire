# QA

QA audits `main`: it builds the app, runs it with its real engine in a clean
virtual machine for each platform, drives the real window, and scores what
it observes against the documentation. It reports defects; it does not gate
pull requests. How the app is driven is ADR-0014 (architecture decisions
A-48 and A-50); how a run is scored is [criteria.md](criteria.md)
(product decision P-21).

| Path | Contents |
| --- | --- |
| [criteria.md](criteria.md) | Verdicts, severity, criticality, and the evidence a run must carry |
| [coverage.md](coverage.md) | Every documented behaviour, its scenarios, and the last verdict per platform |
| [scenarios/](scenarios/) | The scenario catalogue, one procedure per scenario, each traced to the docs; [TEMPLATE.md](scenarios/TEMPLATE.md) is the form |
| [fixtures/](fixtures/) | The files and server behaviours scenarios download from |
| [harness/](harness/) | The TypeScript harness (WebdriverIO and a `Hypervisor` interface) that runs scenarios |
| [defects.md](defects.md) | Defects found, open questions, and what was checked and matched the docs |
| [reports/](reports/) | The report of each scored run; screenshots and logs stay in `qa-runs/` |
| [soak.md](soak.md) | The release soak (A-74): crash-free sessions and downloads completing without manual retry, per platform, per release candidate |

Run reports, screenshots, and logs are kept outside git, in
`qa-runs/<date>-<platform>-<main sha>/` (A-48). Every report states that only
arm64 builds are exercised.

## Catalogue

| Id | Scenario | Criticality |
| --- | --- | --- |
| QA-WEL-01 | First launch with Skip setup | C1 |
| QA-ADD-01 | Add one link and get the right file | C1 |
| QA-ADD-02 | Add several links at once, with bad lines | C1 |
| QA-ADD-03 | Adding a link that is already in the list | C1 |
| QA-ADD-20 | One link given twice in an add, and duplicate answers that come late (Linux) | C2 |
| QA-ADD-21 | The line beside an unavailable Download, and that it adds nothing (Linux) | C2 |
| QA-CTL-01 | Pause and resume a download | C1 |
| QA-RES-01 | Quit the app mid-download and start it again | C1 |
| QA-RES-02 | The engine dies mid-download | C1 |
| QA-RTY-01 | A failed download is retried by the person | C1 |
| QA-RTY-02 | A busy server asks Bitwire to wait | C1 |
| QA-NET-01 | The network drops for a minute | C1 |
| QA-INT-01 | A checksum the person types | C1 |
| QA-INT-02 | A server that sends a wrong digest | C1 |
| QA-INT-03 | A published checksum next to the file | C1 |
| QA-FIN-01 | Saving next to a file with the same name | C1 |
| QA-REM-01 | Remove a finished download and keep its file | C1 |
| QA-REM-02 | Remove a finished download and send its file to the Trash | C1 |
| QA-CAN-01 | Cancel an unfinished download | C1 |
| QA-WEL-10 | Walk every built step and keep the defaults | C1 |
| QA-WEL-11 | Choose a folder and sorting in the flow, and folders it refuses | C1 |
| QA-WEL-12 | Back and Skip setup part-way through | C2 |
| QA-WEL-13 | Run setup again from Settings, and where the main window returns | C2 |
| QA-WEL-14 | A data folder that was already in use | C1 |
| QA-WEL-15 | The browser step | C2 |
| QA-WEL-16 | What counts as a data folder already set up (the engine's rule, through the CLI) | C2 |
| QA-CRH-01 | Crash reports are off until the person turns them on | C1 |
| QA-CRH-02 | A crash with crash reports on | C1 |
| QA-CRH-03 | At most ten reports are kept | C3 |
| QA-CRH-04 | Crash reports: off by default, turned on from the CLI, and what a process ended by a signal leaves (Linux) | C1 |
| QA-PRX-01 | An HTTP proxy carries a download, and what goes around it | C1 |
| QA-PRX-02 | A SOCKS5 proxy, and who looks up the name | C1 |
| QA-PRX-03 | A proxy that goes away or refuses never leads to a direct connection | C1 |
| QA-PRX-04 | Settings and links the proxy rules refuse | C2 |
| QA-DET-01 | One download's detail pane, while it downloads and once it completes | C2 |
| QA-QUE-01 | A new queue, a queue's downloads at once, pausing a queue, and deleting one | C2 |
| QA-REQ-01 | A download's own header, cookie, user agent and referrer reach the server | C2 |
| QA-REQ-02 | A download behind a Basic sign-in, signed in from the add dialog | C2 |
| QA-EXT-01 | A clicked link is taken over and completes in Bitwire | C1 |
| QA-EXT-02 | A download behind a cookie sign-in | C1 |
| QA-EXT-03 | With Bitwire not running, the browser downloads | C1 |
| QA-EXT-04 | Letting the browser keep one download, and turning capture off | C2 |
| QA-EXT-05 | Site rules, from the popup and shared with the app | C2 |
| QA-EXT-06 | The context menu's three items | C2 |
| QA-EXT-07 | What is not captured | C2 |
| QA-EXT-08 | When Bitwire cannot take a download | C2 |
| QA-EXT-09 | The welcome tab, the popup and the options page | C2 |
| QA-PRV-01 | A private download leaves no history | C1 |
| QA-SET-00 | The sections the Settings window has | C2 |
| QA-SET-40 | Every section shows the documented defaults | C2 |
| QA-SET-41 | A change applies at once, a wrong value does not, and defaults come back | C2 |
| QA-SET-42 | Settings while the engine is stopped | C2 |
| QA-SET-43 | Settings comes forward after work in the main window | C2 |
| QA-SET-44 | Keep only the last downloads in history | C2 |
| QA-SET-45 | Keep history: when the number is saved, and the question while a change is under way | C2 |
| QA-SET-01 | Add a category of my own and have downloads sorted into it | C2 |
| QA-SET-02 | What the category sheet refuses | C2 |
| QA-SET-03 | Edit a built-in category, remove my own, restore | C2 |
| QA-SET-46 | Categories: the Remove and Restore questions while the engine is asked, and a refusal shown in the question (Linux) | C2 |
| QA-SET-10 | Download through a manual proxy | C2 |
| QA-SET-20 | Browser integration section | C2 |
| QA-SET-30 | Plugins section | C2 |
| QA-SET-31 | Settings → Plugins with nothing installed: the list, Install from file…, and the engine ending (Linux) | C2 |
| QA-LSU-01 | The sidebar's numbers follow the engine | C2 |
| QA-LSU-02 | More than 1,000 selected: five actions are disabled with a reason | C3 |
| QA-LSU-03 | No failed-load banner is left after the engine ends or is held (Linux) | C2 |
| QA-APP-10 | Opening Bitwire again brings its window forward (Linux) | C2 |
| QA-APP-11 | A second start from the launcher hands its activation token on (Linux) | C3 |
| QA-APP-12 | A link or file handed to a second start reaches the add dialog (Linux; evidence for #286) | C2 |
| QA-APP-13 | A first start with a link opens the add dialog (Linux; evidence for #286) | C2 |
| QA-APP-14 | Clicking a notification brings Bitwire forward (Linux) | C3 |
| QA-APP-15 | Repeated starts with no token each ask for attention (Linux) | C3 |
| QA-APP-16 | Programs the shell starts do not inherit its activation token (Linux) | C3 |
| QA-APP-17 | Launcher-started app, second launcher start: the token arrives (Linux) | C3 |
| QA-APP-18 | Shell-started app, second launcher start: the token arrives (Linux) | C3 |
| QA-APP-19 | Launcher-started app whose entry name has no space, second launcher start: the token arrives (Linux) | C3 |
| QA-APP-20 | A token's shape: a control character is refused by the process that reads it, a space and é are not (Linux) | C3 |
| QA-APP-21 | A first start from the launcher comes in front of an open window and takes the keyboard (Linux) | C3 |
| QA-APP-22 | The Start failed screen for three causes, in English (Linux) | C2 |
| QA-PAL-01 | Open, read, move, and close the palette | C2 |
| QA-PAL-02 | Run commands from the palette | C2 |
| QA-PAL-03 | Find a download, add a link, and search from the palette | C2 |
| QA-APP-01 | Themes, density, and the window that comes back as it was left | C2 |
| QA-APP-02 | The documented shortcuts | C1 |
| QA-FBK-01 | Messages appear where the documentation puts them | C2 |
| QA-ADP-01 | Adapters are not shown as such | C3 |

QA-APP-10, 11 and 14 to 20 check Linux window activation against text that PR #251 adds (FEATURES §F-5.1 Settings, Window, under P-67; ARCHITECTURE §10.1). They apply from the build that includes #251; on an earlier build their verdict is NOT BUILT, not FAIL. The macOS base script records the restore image's SHA-256 beside it as a record, not a check: the image is Apple's, signed, and restored by Virtualization.framework.

## Release soak

| Id | Scenario | Criticality |
| --- | --- | --- |
| QA-SOAK-01 | A thousand short sessions | C1 (release gate) |
| QA-SOAK-02 | One day without stopping | C1 (release gate) |
