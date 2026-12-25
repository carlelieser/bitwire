# QA coverage against the documentation

One row per documented feature (FEATURES feature index) and per F-5.1 subsection. Built from `main` at the commit named in each run report. Verdicts are the last scored run per platform; `—` = not run yet. Linux: run 2026-12-24T2105 on main d2fd7b26, the whole catalogue, alone ([report](reports/2026-12-24T2105-linux-d2fd7b26.md)), with later rows from QA B's runs as named in them. Runs T1645 and T1824 were on 64e8aca0, which is a merge into PR #251's branch and not main, so they are kept in `reports/` and marked as such and give no verdict here; earlier runs on 216b7b73 (T1304, the last whole run before this one), 4e95327a and a3b39064 are in `reports/`; screenshots and logs in `qa-runs/`, outside git). Defect ids are in [defects.md](defects.md). A row with no scenario is UNTESTED. Later-tier rows are NOT BUILT by [criteria §2](criteria.md#2-verdict-per-check) unless main says otherwise.

Milestones (ROADMAP): the Tier column is the milestone a row belongs to. `MVP` is v0.1 and the release gate is v0.1's Release line; `v0.2` and `v0.3` are those milestones; `v0.4`, `v1` and `Later` are outside the managed scope and are not counted. A feature the docs say is not built reads NOT BUILT on every platform. Windows is parked until the first release (A-144): its rows do not count toward closing a milestone. Counts per milestone, from `pnpm -s coverage --write` in `qa/harness` (rows; rows with a verdict, NOT BUILT included; PASS rows; FAIL or PARTIAL rows):

<!-- counts:start -->
| Milestone | Platform | Rows | With a verdict | Passing | Failing |
| --- | --- | --- | --- | --- | --- |
| v0.1 | macOS | 36 | 1 | 0 | 0 |
| v0.1 | Windows | 36 | 1 | 0 | 0 |
| v0.1 | Linux | 36 | 26 | 19 | 5 |
| v0.2 | macOS | 8 | 8 | 0 | 0 |
| v0.2 | Windows | 8 | 8 | 0 | 0 |
| v0.2 | Linux | 8 | 8 | 0 | 0 |
| v0.3 | macOS | 4 | 4 | 0 | 0 |
| v0.3 | Windows | 4 | 4 | 0 | 0 |
| v0.3 | Linux | 4 | 4 | 0 | 0 |
<!-- counts:end -->

Finer coverage (each acceptance criterion and each message table row) is added as scenarios grow; partial coverage is stated in the Scenarios column.

| Doc reference | Feature | Tier | On main (per docs) | Scenarios | macOS | Windows | Linux | Defects |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| FEATURES §F-1.1 | Add from URL | MVP | current (MVP) | QA-ADD-01, QA-ADD-02, QA-ADD-03 | — | — | PASS | — |
| FEATURES §F-1.2 | Clipboard monitor | MVP | current (MVP) | UNTESTED | — | — | — | — |
| FEATURES §F-1.3 | Drag and drop | MVP | current (MVP) | UNTESTED | — | — | — | — |
| FEATURES §F-1.4 | Browser capture | MVP | NOT BUILT (status clause, #231) | QA-EXT (to be written with the extension, P-44) | — | — | NOT BUILT | — |
| FEATURES §F-1.5 | Batch and pattern add | v0.2 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-1.6 | Link resolvers | v0.2 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-1.7 | Feeds and watch folders | Later | pending (later tier) | — | — | — | — | — |
| FEATURES §F-2.1 | Segmented HTTP(S) | MVP | current (MVP) | QA-ADD-01 (single connection path only) | — | — | PASS | — |
| FEATURES §F-2.2 | Resume | MVP | current (MVP) | QA-CTL-01, QA-RES-01, QA-RES-02, QA-RTY-01 | — | — | PASS | — |
| FEATURES §F-2.3 | Retries and backoff | MVP | current (MVP) | QA-RTY-01, QA-RTY-02, QA-NET-01 | — | — | PASS | — |
| FEATURES §F-2.4 | Bandwidth limits | MVP | current (MVP) | UNTESTED | — | — | — | — |
| FEATURES §F-2.5 | Proxies | MVP | not built (F-2.5: "Proxies are decided as this section says, but not built yet"); #294 is slice 1 | UNTESTED | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-2.6 | Custom request options | MVP | current (MVP) | UNTESTED | — | — | — | — |
| FEATURES §F-2.7 | HTTP/3 | v0.4 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-2.8 | Mirrors and multi-source | v0.2 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-2.9 | FTP / FTPS / SFTP | v0.3 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-2.10 | BitTorrent | v0.3 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-2.11 | HLS / DASH | v0.3 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-2.12 | Network awareness | v1 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-2.13 | TLS client certificates | v1 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-3.1 | Queues | MVP | current (MVP) | UNTESTED | — | — | — | — |
| FEATURES §F-3.2 | Job controls | MVP | current (MVP) | QA-CTL-01, QA-RTY-01, QA-REM-01, QA-REM-02, QA-CAN-01 (pause/resume, retry, remove, cancel only) | — | — | PASS | — |
| FEATURES §F-3.3 | Categories | MVP | current (MVP) | QA-LST-01 (categories by extension, as the sidebar counts them); QA-SET-01, QA-SET-02, QA-SET-03 by QA B on main 216b7b73 (a person's category, the folder rule with sorting on, remove and restore; QA-SET-03 check 3.1 held for QA-QB5); QA-SET-46 by QA B on main 8d9be821, [T0425](reports/2026-12-25T0425-linux-8d9be821.md), 6/7 (#424: the Remove and Restore questions stay open while the engine is asked, and a refusal shows in the question; the one fail is the focus after a refusal, on Remove where P-101 says Keep, known as #428; the row verdict is not changed by it) | — | — | PASS | — |
| FEATURES §F-3.4 | History and search | MVP | current (MVP) | QA-LST-01 (search by name in the job list only); QA-SET-44 by QA B on main bba7aaed, run 2026-12-24T1433 (keep history by item count and its confirmation; retention by days not covered) | — | — | PASS | — |
| FEATURES §F-3.5 | Scheduler | v0.2 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-3.6 | Rules engine | v0.2 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-3.7 | Filename templates | v0.2 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-3.8 | Completion actions | v1 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-3.9 | Tags | v1 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-4.1 | Checksum verification | MVP | current (MVP) | QA-INT-01, QA-INT-02, QA-INT-03 | — | — | PASS | — |
| FEATURES §F-4.2 | Naming and atomic finalize | MVP | current (MVP) | QA-ADD-01, QA-FIN-01 (rename policy only) | — | — | PASS | — |
| FEATURES §F-4.3 | Signature verification | v1 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-4.4 | Post-processing pipeline | v0.2 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-5.1 | Desktop app | MVP | current (MVP) | QA-APP-01, QA-APP-02 (written, not yet run). QA-APP-10 to QA-APP-19 by QA B (Linux window activation, P-67 and ARCHITECTURE §10.1 as #251 writes them): run only on #251's branch heads, not on main, so no verdict here; on a build without #251 their checks are NOT BUILT, not FAIL. QA-APP-12 and QA-APP-13 are evidence for #286 | QA-APP-01, QA-APP-02 (written, not yet run). QA-APP-10 to QA-APP-21 by QA B (Linux window activation, P-67 and ARCHITECTURE §10.1, on main since #251; on an earlier build their checks are NOT BUILT, not FAIL). QA-APP-22 by QA B (the Start failed screen for three causes, in English, #391). QA-APP-12 and QA-APP-13 record what a link or file given to a start does, which is not built (#286) | — | PASS (bringing a window forward and the Start failed screen only), QA B on main 9117abac: [T0042](reports/2026-12-25T0042-linux-9117abac.md) (QA-APP-22 6/6; the screen has no View log, #412); on main 1ae97d66: [T2355](reports/2026-12-24T2355-linux-1ae97d66.md) (QA-APP-10 5/5, QA-APP-11 2/2, QA-APP-14 1/1, QA-APP-15 1/1, QA-APP-16 2/2, QA-APP-17 to 19 1/1 each, QA-APP-20 4/4, QA-APP-21 2/2; QA-APP-12 0/4 and QA-APP-13 0/1 are #286, not built; X11, KDE and a packaged launcher entry not run) | — |
| FEATURES §F-5.1 Welcome flow | Desktop app: Welcome flow | MVP | current (MVP) | QA-WEL-01; QA-WEL-16 by QA B on main d2fd7b26, [T2344](reports/2026-12-24T2344-linux-d2fd7b26.md), 5/5 (the engine's rule through the CLI: a new folder and an unused one read 0, one with a changed setting reads 1 after the update, reset keeps it; not run: a download added, a queue created, a plugin, the extension); QA-WEL-10, QA-WEL-11, QA-WEL-12 by QA B on main 8d9be821, [T0427](reports/2026-12-25T0427-linux-8d9be821.md), 5/5, 3/3, 3/3 (#387: the two built steps, defaults kept, a folder chosen and refused folders, Back and Skip setup, no flow on the second start); QA-WEL-13 by QA B on main 8d9be821, [T0441](reports/2026-12-25T0441-linux-8d9be821.md), 5/5 (#427: Run setup again starts from the current values and returns to the view, search and selection) | — | — | PARTIAL (steps 1 and 2 and Run setup again PASS on 8d9be821; steps 3 to 5 NOT BUILT, #256; QA-WEL-01 is being rewritten for the flow by QA A; not reached by hand: the refused-save alert, the engine stopped during the flow, a second window during the flow, Run setup again at Start failed; window size BLOCKED: VM display) | QA-D1 (#256) |
| FEATURES §F-5.1 Sidebar | Desktop app: Sidebar | MVP | current (MVP) | QA-LST-01 (counts and choosing a view only); QA-LSU-01 by QA B on main ca1d9324 (counts against the engine after an add, a bulk remove and an engine restart: [T1454](reports/2026-12-24T1454-linux-ca1d9324.md), 4/4, with QA-LST-01 7/7); QA-LSU-03 by QA B on main 65184a34, [T0353](reports/2026-12-25T0353-linux-65184a34.md), 2/2 (#408: no failed-load banner is left after the engine ends or is held 45 s; no such banner ever showed, so the banner going is NOT REACHED in the real app) | — | — | PASS | — |
| FEATURES §F-5.1 Empty states | Desktop app: Empty states | MVP | current (MVP) | QA-WEL-01 (All, first run only) | — | — | PASS | — |
| FEATURES §F-5.1 Engine connection | Desktop app: Engine connection | MVP | current (MVP) | QA-RES-02 | — | — | PASS | — |
| FEATURES §F-5.1 Status bar | Desktop app: Status bar | MVP | current (MVP) | UNTESTED | — | — | — | — |
| FEATURES §F-5.1 Feedback components | Desktop app: Feedback components | MVP | current (MVP) | QA-FBK-01 (written, not yet run) | — | — | — | — |
| FEATURES §F-5.1 Job list | Desktop app: Job list | MVP | current (MVP) | QA-LST-01 (view title, search field, Filter by state only); QA-LSU-02 by QA B on main ff4e8056 (the context menu and shortcuts above 1,000 selected: [T1757](reports/2026-12-24T1757-linux-ff4e8056.md)) | — | — | PASS | — |
| FEATURES §F-5.1 Detail pane | Desktop app: Detail pane | MVP | current (MVP) | QA-LSU-02 check 2.2 by QA B on main ff4e8056 (the pane with several downloads selected only; the rest of the pane is UNTESTED): [T1757](reports/2026-12-24T1757-linux-ff4e8056.md) | — | — | FAIL (QA-DB5, #299) | — |
| FEATURES §F-5.1 Tray and menu bar | Desktop app: Tray and menu bar | MVP | current (MVP) | QA-RES-01 (Stop downloads and quit only) | — | — | PASS | — |
| FEATURES §F-5.1 Settings | Desktop app: Settings | MVP | current (MVP); Proxies, Browser integration, Privacy, Plugins sections NOT BUILT (TODO) | QA-SET-00, QA-SET-40, QA-SET-43, QA-SET-44, QA-SET-01, QA-SET-02, QA-SET-03 (sections, defaults, the window coming forward, Keep history by items, Categories; a changed value, a wrong value, Restore defaults and the stopped engine are QA-SET-41/42, not yet run); QA-SET-45 by QA B on main d2fd7b26, [T2342](reports/2026-12-24T2342-linux-d2fd7b26.md), 7/10 (Keep history: + and − save nothing, Enter, leaving the field, Esc, the question asked once, Keep current setting, a change confirmed while the engine is held; fails 3.2, 5.2 and 6.1, ruled defects in P-101, issue #380: a key just after the one that opened the question moves the focus to Remove from history, the field behind the question shows another number than the one asked about, and no control has the focus while the change is under way; not run: a value refused after the question, the arrow keys, Days…) | — | — | FAIL (QA-SET-45 3.2, 5.2, 6.1, #380; QA-SET-43 3.1 failed up to main d2fd7b26 and since #251 passes in two runs of three: [T2355](reports/2026-12-24T2355-linux-1ae97d66.md) 3/3 on main 1ae97d66, [T0042](reports/2026-12-25T0042-linux-9117abac.md) 2/3 and [T0046](reports/2026-12-25T0046-linux-9117abac.md) 3/3 on main 9117abac, #261 stays open), QA B runs on main 60c83a1c: [T1407](reports/2026-12-24T1407-linux-60c83a1c.md) (QA-SET-00 3/3, QA-SET-40 11/11, QA-SET-03 5/5), [T1421](reports/2026-12-24T1421-linux-60c83a1c.md) (QA-SET-43 2/3); on main bba7aaed: [T1433](reports/2026-12-24T1433-linux-bba7aaed.md) (QA-SET-44 6/6, QA-SET-40 11/11, QA-SET-00 3/3); QA-SET-01 8/8 and QA-SET-02 6/6 on 216b7b73: [T1239](reports/2026-12-24T1239-linux-216b7b73.md), [T1245](reports/2026-12-24T1245-linux-216b7b73.md) | QA-DB3 (QA-DB1, QA-DB2 fixed) |
| FEATURES §F-5.1 Job editor | Desktop app: Job editor | MVP | current (MVP) | UNTESTED | — | — | — | — |
| FEATURES §F-5.1 Confirmation dialogs | Desktop app: Confirmation dialogs | MVP | current (MVP) | QA-REM-01, QA-REM-02, QA-CAN-01 | — | — | PASS | — |
| FEATURES §F-5.1 Command palette | Desktop app: Command palette | MVP | current (MVP) | QA-PAL-01, QA-PAL-02, QA-PAL-03 by QA B on main ff4e8056: [T2023](reports/2026-12-24T2023-linux-ff4e8056.md), 7/8, 8/8, 8/9. Fails: QA-PAL-01 1.4 under P-76 (6 whole rows of 9 and a cut 7th) and QA-PAL-03 1.2 under P-96 (after typing, the highlight is on the second row). Not measured: the shadow at the list's edge, any colour on screen. Not run: plugin actions, the Selection group beyond Pause, a short window, macOS, Windows | — | — | FAIL | QA-DB6 (#307), QA-DB7 (#377) |
| FEATURES §F-5.1 Add dialog | Desktop app: Add dialog | MVP | current (MVP) | QA-ADD-01, QA-ADD-02, QA-ADD-03, QA-INT-01, QA-INT-03, QA-FIN-01 | —; QA-ADD-20 by QA B on main 9117abac, [T0051](reports/2026-12-25T0051-linux-9117abac.md), 8/8 (#248: a link given twice makes one download; duplicate answers that come late; the row verdict is not changed by it); QA-ADD-21 by QA B on main 65184a34, [T0347](reports/2026-12-25T0347-linux-65184a34.md), 9/9 (#409: the four lines beside an unavailable Download, focus on it, and that Enter, Space, a click and Ctrl+Enter add nothing; the row verdict is not changed by it) | — | PASS (QA-ADD-03 5/5 on main 65184a34, [T0136](reports/2026-12-25T0136-linux-65184a34.md): the Nothing to add line beside an unavailable Download, #409; check 5.1, two rows of one link, makes one download, #372; the other scenarios as in T2105) | QA-D3 (fixed, #409) |
| FEATURES §F-5.2 | CLI | MVP | current (MVP) | QA-CLI-01 (`--no-spawn`, `ls` and `ls --all` on a download the app added, `show`, `pause` and `resume` by id prefix, `rm` refused without `--yes` then `rm --yes --cancel`, `config`, `limit` with the status bar following): [T0350](reports/2026-12-25T0350-linux-65184a34.md) on main 65184a34, 11/11 | — | — | PASS for what is built (`--no-spawn`, `ls`, `show`, `pause`, `resume`, `rm`, `config`, `limit`, 11/11); `add` NOT BUILT under the F-5.2 status clause (P-42); `retry` and `mv` built but not yet in the scenario | — |
| FEATURES §F-5.3 | RPC API | MVP | current (MVP) | UNTESTED | — | — | — | — |
| FEATURES §F-5.4 | Remote engine and web UI | v0.4 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-5.5 | aria2 RPC shim | v0.4 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-5.6 | Mobile | Later | pending (later tier) | — | — | — | — | — |
| FEATURES §F-6.1 | Adapter architecture | MVP | current (MVP) | QA-ADP-01 (that Settings names no adapter; the layer check and contract suites are build checks, not QA's) | — | — | PASS ([T1241](reports/2026-12-24T1241-linux-216b7b73.md)) | — |
| FEATURES §F-6.2 | Plugins | v0.2 | pending (later tier); Settings → Plugins is on main since #250 | QA-SET-31 by QA B on main 9117abac: [T0356](reports/2026-12-25T0356-linux-9117abac.md), 4/4 (the empty list, **Install from file…** and its picker, a file that is no package refused under the button, the section after the engine ends) | NOT BUILT | NOT BUILT | BLOCKED by #417 for all but the empty section: with no sample package the install review, a plugin's states, on and off, removing, the permissions sheet and a plugin's settings tab are NOT REACHABLE BY A PERSON; what can be reached passes 4/4 | #444 |
| FEATURES §F-6.3 | Plugin registry | v0.3 | pending (later tier) | — | NOT BUILT | NOT BUILT | NOT BUILT | — |
| FEATURES §F-7.1 | Import/export | v1 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-7.2 | Portable mode | v1 | pending (later tier) | — | — | — | — | — |
| FEATURES §F-7.3 | Privacy controls | MVP | current (MVP) | QA-WEL-01 (defaults only) | — | — | FAIL | QA-D2 |
| SPEC §8 (A-74) | Success metrics: crash-free sessions, downloads completing without manual retry | Release gate | per A-74 (SPEC text pending) | QA-SOAK-01, QA-SOAK-02 (planned, not built) | — | — | — | — |

Other documents, not yet broken into rows: SPEC §6 non-functional requirements (NFR-P/R/S/C), DESIGN §2–§4 rules, PLUGINS (v0.2), ARCHITECTURE (mechanism; QA scores only what a person can observe). All UNTESTED.
