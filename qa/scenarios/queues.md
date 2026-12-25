# Queues: making a queue, its downloads at once, pausing and deleting one

Fields follow [TEMPLATE.md](TEMPLATE.md). Added 2026-12-25 by QA A. The exact
documentation each check is judged by is quoted in the scenario's code
(`harness/src/scenarios/queueSpecs.ts`) and printed in every run report.

## QA-QUE-01: A new queue, a queue's downloads at once, pausing a queue, and deleting one

- Journey: a person sets up a queue of their own, limits how many downloads run at once, pauses and resumes a queue, and removes a queue they no longer need.
- Criticality: C2.
- Tier: MVP.
- Platforms: macOS, Windows, Linux (run on Linux; macOS and Windows are parked, A-160 and A-144).
- Network: host-only.
- Documentation:
  - D1 `docs/FEATURES.md` §F-3.1 Queues, its bullets and its Accept line.
  - D2 `docs/FEATURES.md` §5 Sidebar, item 3 Queues, and its Menu, Sheet and Focus rows.
  - D3 `docs/FEATURES.md` §5 Context menu, **Move to queue ▸**.
  - D4 `docs/FEATURES.md` §5 Messages, the "Delete queue" confirmation.
  - D5 Product ruling P-127: {name} in a name-clash refusal is the existing queue's name as the sidebar shows it.
- Preconditions: VM snapshot `qa-base`; a fresh profile, welcome flow skipped by the harness.
- Fixtures: FX-LARGE, five times, as `…/files/large.bin?q=1` to `?q=5` (the server ignores the query, so each is the same 200 MB file paced at 4 MB/s, and no row is a duplicate of another).
- Steps (keys are real; sheets and menus open from the sidebar or a row with `Shift+F10`):
  1. Click **+** beside Queues. Wait: the sheet, bound 2 s.
     - Check 1.1 [D2]: the sheet is titled "New queue"; Downloads at once reads 3; Speed limit reads "No limit".
     - Check 1.2 [D2, D5]: Name of three spaces reads "Enter a name."; Name `default` reads "A queue named Default already exists."; Save is disabled for both.
     - Then Name `  Two  ` and Downloads at once `2`, then `Enter`. Wait: the sheet closes, bound 5 s.
     - Check 1.3 [D1, D2]: the sidebar lists Default, then Two; the engine (`queue.list`, read only) holds "Two" running 2 at once.
     - Check 1.4 [D2]: the focus is on **+**.
  2. Default's menu **Edit…**. Set Downloads at once to `2`, then `Enter`.
     - Check 2.1 [D2]: the sheet was titled "Edit queue" and held Default and 3; the engine's Default queue now runs 2 at once.
  3. Add the five links through the add dialog, then open the Default queue. Wait: two running, bound 20 s. Then read the engine for 15 s.
     - Check 2.2 [D1 Accept]: never more than 2 active, and the 2 active are the first two rows of the list.
  4. Select the first row and press `Space`. Wait: the third row's download is active, bound 10 s.
     - Check 2.3 [D1 Accept]: the first is paused, the second and third active, the fourth and fifth not started.
  5. Default's menu **Pause**. Wait: all five paused, bound 5 s. Then read for 5 s.
     - Check 3.1 [D1, D2]: all five paused; none active in those 5 s; the menu offers Resume and not Pause.
     - Check 3.2 [D2]: the paused queue's icon (NOT BUILT, as FEATURES says).
     - Then Default's menu **Resume**. Wait: bound 5 s.
     - Check 3.3 [D1]: the four its pause paused are no longer paused; the first, which the person paused, stays paused.
  6. The fifth row's menu **Move to queue ▸ Two**. Wait: the engine has it in Two, bound 5 s.
     - Check 4.1 [D3]: it is in Two.
     - Then Two's menu **Delete…**.
     - Check 4.2 [D4]: "Delete the queue Two?", "Its 1 download moves to the Default queue.", buttons Keep and Delete queue.
     - Then **Delete queue**. Wait: Two leaves the engine, bound 5 s.
     - Check 4.3 [D1, D2]: Two is gone from the sidebar and the engine; the fifth download is in Default; Default's menu has no Delete….
     - Check 4.4 [D2]: the focus is on the Default queue.
- Goal: the queue's pause holds and is undone as documented (3.1, 3.3), and a deleted queue's download lands in Default (4.3).
- Teardown: revert the VM to `qa-base`.
- Not built: Check 3.2. Also not checked, because FEATURES says it is not built: lowering a queue's limit below the number running, a queue folder followed by its downloads, and the folder refusal. Not covered: drag and `Alt+↑/↓` reorder, a queue's speed limit, and a queue deleted while paused.
