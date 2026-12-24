# Release soak

The soak measures two SPEC §8 metrics on every release candidate:

- crash-free sessions;
- downloads completing without manual retry.

It does this from runs the project makes itself; nothing is collected from
anyone. It is a release gate: a candidate whose soak misses a SPEC §8 target is
not released (A-74, as amended by P-33). The scenarios are in
[scenarios/soak.md](scenarios/soak.md). QA's ordinary scenario runs (the
catalogue) feed the same two counts.

Source: A-74 in `decisions/architecture.md`. Until its spec text lands in
`docs/SPEC.md` §8 and `docs/ARCHITECTURE.md` §15, this plan cites A-74.

## 1. What runs, per platform, per release candidate

| Part | What | Scenario |
| --- | --- | --- |
| Short sessions | At least 1,000 scripted sessions. Each one starts the app, runs one workload from the rotation in §3, quits, and checks the next start. | QA-SOAK-01 |
| Long session | One continuous 24-hour session under load, ending with a quit and a checked start. | QA-SOAK-02 |

- **Platforms:** macOS, Windows and Linux, on QA's VM matrix (ADR-0014). All
  are arm64 builds, the same gap A-48 states.
- **Build:** the release candidate's own artifacts. These are installed as a
  person installs them once the bundles carry `bitwired`; until then, the way
  the catalogue runs do.
- **One VM at a time (A-48).** One platform's soak takes about 10 hours of
  short sessions (§4) plus 24 hours, about 34 hours in all. The three
  platforms take about 4½ days per candidate. The release schedule has to
  allow for this; to shorten it, the short sessions of one platform could
  overlap another platform's long session. That would need a change to
  A-48's one-VM rule, so it is a question for the architect (§7, Q-S3).

## 2. When a session is crash-free

A-74: "A session is not crash-free when any Bitwire process ends without being
asked to, or the next start logs `interrupted`."

The harness decides it from three things:

- **Processes.** The harness records the pids of `bitwire-desktop` and
  `bitwired` when the session starts and watches them until it asks them to
  quit. Any of these is a crash:
  - either process exits before the quit was asked for;
  - the engine's pid changes during the session. The window restarts an
    engine that died (FEATURES §F-5.1 Engine connection), so a new pid means
    the old engine ended unasked.
- **The next start.** Each session ends with a quit. The next session's start
  reads the job log through the read-only reader, and any `interrupted` entry
  newer than the previous session's start marks the previous session as not
  crash-free. ARCHITECTURE §Job log: the engine logs `interrupted` "for a job
  whose newest entry is not `stopped`, which only a crash leaves".
- **The OS's crash records**, kept as evidence and compared with the two above:
  - Linux: `coredumpctl` and the user journal;
  - Windows: Windows Error Reporting's ReportArchive;
  - macOS: `~/Library/Logs/DiagnosticReports`.

  A crash record for a Bitwire binary with no matching process finding is
  reported as UNCLEAR to the architect, not dropped.

A hang counts as a failed session, not a crash: the workload's step passes its
bound, or the quit does not end the processes within its bound. It is reported
apart, with the same evidence, because it breaks a session just as a crash
does.

## 3. Workload rotation (QA-SOAK-01)

Sessions cycle through these workloads in a fixed order, so every
candidate's soak is the same. All of them use the fixture server (host-only
network, A-48), and every job in them is expected to complete:

| # | Workload | From |
| --- | --- | --- |
| W1 | Add one small file (FX-SMALL); wait for Completed | QA-ADD-01 |
| W2 | Paste four links, one of which 404s; the three good ones complete; the 404 row is unchecked and never becomes a job | QA-ADD-02 |
| W3 | Add the large file (FX-LARGE); pause at 20 %; resume; wait for Completed | QA-CTL-01 |
| W4 | Add the busy file (FX-503); it waits out `Retry-After`; wait for Completed | QA-RTY-02 |
| W5 | Add a file with its checksum typed; wait for Verified | QA-INT-01 |
| W6 | Add FX-SIDECAR with the published checksum; wait for Verified | QA-INT-03 |
| W7 | Add a file whose name is taken; it saves as `name (1).ext` | QA-FIN-01 |
| W8 | Remove a finished download and undo it; remove one to the Trash | QA-REM-01, QA-REM-02 |
| W9 | Start the large file and cancel it | QA-CAN-01 |
| W10 | Add the large file; **Stop downloads and quit** at 20 %. The next session first finds it Paused, resumes it with `Space` and waits for Completed, then runs its own workload | QA-RES-01 |

- **How sessions quit:**
  - Every session quits from the tray. **Stop downloads and quit** is listed
    only while jobs are active (FEATURES §F-5.1 Tray, Lifecycle), so:
  - W10 ends with **Stop downloads and quit** at 20 %. Both processes must
    exit within 15 s, and the next start finds the engine new.
  - Other sessions end with **Quit Bitwire**. The window must exit within
    15 s. The engine stays, as FEATURES says ("exits per
    `engine.idle_exit`"), so the next session's window connects to the same
    engine, and its pid must be unchanged.
  - Sessions 25, 75, 125 and so on (one in fifty, all W5) also wait for
    that idle exit. The harness sets
    `engine.idle_exit` to `1m`, the lowest value the engine accepts (a
    duration of 1 min to 24 h; the Settings select's lowest is 5 min), with
    the CLI's `config set` at the start of the soak. The wait is bounded at
    90 s, and the next start finds the engine new.
- **Workloads not used:** those whose job fails on purpose (FX-500's
  exhausted retries, the wrong digest) stay in the catalogue, not the soak.
  This keeps "downloads completing without manual retry" a measure of
  downloads that should complete (§5; question Q-S1 asks whether that
  reading is right).
- **The profile:** it persists across the sessions of one soak, as a person's
  history does. Every 100 sessions the harness deletes the files of completed
  jobs from the download folder, so the disk does not fill. The jobs stay
  listed (the default retention keeps them forever). That deletion is
  recorded and is not a workload.
- **Session-unique links:** each session's links carry a query
  `?soak=<session>`, which the fixture server ignores. No link is a
  duplicate of an earlier session's, and the next start knows which jobs
  were the previous session's.
- **Benchmark hosts:** A-74 also names "the benchmark hosts". The public
  benchmark suite of SPEC §8 (20 hosts) is not in the repository yet
  (`bench/` holds baselines only), and reaching real hosts needs an
  internet-tagged run under A-50. Until both exist, the soak uses the fixture
  server only; this is a stated gap in each soak report, not a silent
  omission (question Q-S2).

## 4. Long session (QA-SOAK-02)

One app session, started once and kept for 24 hours under steady load:

- **Steady load:** a queue that always holds work.
  - Every 10 minutes the harness adds a batch: FX-LARGE, FX-SMALL ×3, FX-CD
    and FX-SIDECAR.
  - Once an hour, one large download is paused and resumed.
  - Every 6 hours (from hour 3), one finished download is removed, taken
    back with Undo, and removed again with its file moved to the Trash.
  - Every hour, the files of completed jobs are deleted from the download
    folder (housekeeping, as in §3).
  - Once a day (at hour 12), the network link is cut for 60 s, as in
    QA-NET-01.
- **Every 5 minutes it samples:** the processes' pids and resident memory,
  the engine's open file count, the job counts by state, and the window's
  responsiveness (a WebDriver read answered within 2 s). The samples are kept
  as evidence; A-74 sets no memory target, so growth is reported but not
  scored. A target would be a product question.
- **At 24 hours:** the session quits with **Stop downloads and quit**, and
  the next start is checked for `interrupted`, as in §2.
- **Time:** short sessions run about 30 s each (start about 8 s, workload
  10–30 s, quit and checks about 5 s), so 1,000 of them take about 9 hours.
  The 20 sessions that wait for the engine's idle exit add about 30 min, so
  the short sessions take about 10 hours.

## 5. Results

Each platform's soak writes a report in `qa-runs/` (evidence) and a summary
in `qa/reports/soak-<candidate>-<platform>.md`. The summary gives:

- **Crash-free sessions:** crash-free sessions over all sessions, as a count
  and a percentage, with QA-SOAK-01 and QA-SOAK-02 shown apart. Each
  non-crash-free session is listed with its workload, the process finding,
  the `interrupted` entries and the OS crash record.
- **Downloads completing without manual retry:** jobs that reached Completed
  with no retry made by the harness, over all jobs the soak started, as a
  count and a percentage. Automatic retries (503, the network cut) do not
  disqualify a job; F-2.3's automatic retries are not manual.
- **Hangs:** listed apart.
- **The QA catalogue's share:** the same two counts over the catalogue runs
  made on the candidate, stated apart and combined with the soak's, as A-74
  asks.
- **Gate:** for each metric, the result against the SPEC §8 target for the
  release's tier:

  | Metric | v0.1 | v1.0 |
  | --- | --- | --- |
  | Crash-free sessions | ≥ 99.5 % | ≥ 99.9 % |
  | Downloads completing without manual retry | ≥ 97 % | ≥ 99 % |

  At 1,001 sessions, v0.1 allows at most 5 sessions that are not crash-free;
  v1.0 allows at most 1. The summary says PASS or FAIL for each metric. A
  FAIL on any platform means the candidate is not released (A-74).

The soak reports results; it does not decide releases. The release owner
reads the summary, and docs/RELEASING.md holds the gate.

## 6. Building it

In order, each a qa/-only PR:

1. This plan and the scenario file. Ask the architect Q-S1 to Q-S3.
2. Harness:
   - a session loop that reuses the catalogue's steps as workloads;
   - the process watcher and the `interrupted` check;
   - OS crash-record collection;
   - counters and the soak summary;
   - a `--soak short|long` mode.
   Proved with a 50-session run and a 1-hour long session on Linux.
3. The first full soak on Linux against the then-current `main`, reported as
   a dry run because it is not a release candidate.
4. Windows and macOS, as their VMs come up (the macOS VM waits on the
   `qa-webdriver` PR).

## 7. Questions for the architect

- **Q-S1.** A-74 counts "all jobs started", over the soak's and QA's
  downloads. Some catalogue scenarios fail a job on purpose (QA-RTY-01's 500s,
  QA-INT-02's wrong digest), and QA-RTY-01 retries one by hand. Should jobs a
  scenario fails on purpose be left out of the count, as this plan assumes?
- **Q-S2.** "The benchmark hosts": should the soak wait for the public
  benchmark suite and an A-50 internet run, or is the fixture server enough
  for v0.1, with the gap stated?
- **Q-S3.** One VM at a time makes a candidate's soak take about 4½ days.
  Should the soak be allowed to run two VMs at once (one platform's short
  sessions beside another's long session), given the host's memory?
