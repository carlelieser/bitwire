# Release soak

Fields follow [TEMPLATE.md](TEMPLATE.md). The plan, including how a crash is
detected, the workload rotation and how results are counted, is in
[../soak.md](../soak.md). Common to both scenarios:

- **Platforms:** macOS, Windows and Linux.
- **Network:** host-only.
- **Build:** the release candidate.
- **Preconditions:** a VM reverted to `qa-base` once, at the start of the
  soak, not per session.
- **Teardown:** the soak's evidence is collected, then the VM is reverted.

These scenarios are scored by counts against SPEC §8's targets rather than
check by check. Each session's own outcome (crash-free or not, each job
completed or not) is recorded with evidence, as for any check.

## QA-SOAK-01: A thousand short sessions

- Journey: start Bitwire, use it for one task, quit it, many times over, as
  people do every day.
- Criticality: C1. Tier: release gate (every release candidate).
- Documentation:
  - D1 A-74: "at least 1,000 short scripted sessions (start, a workload from
    QA's scenarios and the benchmark hosts, quit)"
  - D2 A-74: "A session is not crash-free when any Bitwire process ends
    without being asked to, or the next start logs `interrupted`."
  - D3 A-74: "Downloads completing without manual retry: measured over the
    soak's and QA's downloads (jobs that complete with no person-made retry,
    over all jobs started), with the count stated."
  - D4 SPEC §8: crash-free sessions ≥ 99.5 % (v0.1), ≥ 99.9 % (v1.0);
    downloads completing without manual retry ≥ 97 % (v0.1), ≥ 99 % (v1.0).
  - D5 FEATURES §F-5.1 Tray and menu bar, Lifecycle (**Quit Bitwire**,
    **Stop downloads and quit**).
- Fixtures: FX-SMALL, FX-LARGE, FX-CD, FX-404, FX-503, FX-SIDECAR.
- Steps, per session n = 1 … N (N ≥ 1,000):
  1. Start the app.
     - Wait: the main window shows "Connected ·", bound 30 s.
     - Record the pids of `bitwire-desktop` and `bitwired`.
     - Check n.1 [D2]: the job log has no `interrupted` entry newer than
       session n−1's start, and the engine's pid is session n−1's unless
       session n−1 asked it to stop. If either fails, session n−1 is not
       crash-free.
  2. Run workload W((n−1) mod 10 + 1) from the plan's rotation, through the
     real window as its catalogue scenario does.
     - Wait: that workload's own condition and bound.
     - Check n.2 [D2]: neither recorded process exited and the engine's pid
       did not change.
     - Check n.3 [D3]: every job the workload started reached Completed (or
       Verified) with no retry made by the harness.
  3. Quit from the tray the way the plan's rotation says for session n.
     - Wait: after **Stop downloads and quit**, no `bitwire-desktop` and no
       `bitwired`, bound 15 s. After **Quit Bitwire**, no `bitwire-desktop`,
       bound 15 s; on a session that waits for the idle exit, then no
       `bitwired`, bound 90 s (`engine.idle_exit` is 1 min).
     - Check n.4 [D2, D5]: the processes ended after the quit and not
       before; no new OS crash record names a Bitwire binary. A wait past
       its bound is a hang.
- Result [D4]:
  - crash-free sessions = sessions with checks n.1 (read at session n+1),
    n.2 and n.4 met, over N;
  - downloads completing without manual retry = jobs meeting n.3 over jobs
    started;
  - each is compared with the tier's target.
- Goal: the tier's targets met on this platform.
- Keyboard-alone variant: not run separately; the workloads are the
  catalogue's, whose keyboard variants are scored there.

## QA-SOAK-02: One day without stopping

- Journey: leave Bitwire running for a day with downloads coming and going.
- Criticality: C1. Tier: release gate (every release candidate).
- Documentation:
  - D1 A-74: "plus one continuous 24-hour session under load"
  - D2 A-74: "A session is not crash-free when any Bitwire process ends
    without being asked to, or the next start logs `interrupted`."
  - D3 A-74: downloads completing without manual retry, as in QA-SOAK-01.
  - D4 FEATURES §F-2.3, Accept: "a 60 s network outage consumes zero
    attempts."
- Fixtures: FX-SMALL, FX-LARGE, FX-CD, FX-SIDECAR.
- Steps:
  1. Start the app and record both pids.
     - Wait: "Connected ·", bound 30 s.
  2. For 24 hours, keep the plan's steady load:
     - a batch of adds every 10 minutes;
     - a pause and resume every hour;
     - finished jobs removed every 6 hours;
     - a 60 s link cut at hour 12.

     Every 5 minutes, sample the pids, resident memory, the engine's open
     files, the job counts and the window's answer time.
     - Check 2.1 [D2]: neither process exited and the engine's pid never
       changed.
     - Check 2.2: every sample's window read answered within 2 s. A miss is
       recorded as a hang with its sample.
     - Check 2.3 [D3, D4]: every job added reached Completed with no retry
       made by the harness, the link cut included.
  3. Quit with **Stop downloads and quit**.
     - Wait: no Bitwire process, bound 15 s.
     - Start the app again.
     - Wait: "Connected ·", bound 30 s.
     - Check 3.1 [D2]: both processes ended after the quit and not before.
       The new start's job log has no `interrupted` entry, and no OS crash
       record names a Bitwire binary.
- Result: the session is crash-free when checks 2.1 and 3.1 are met. It is
  counted with QA-SOAK-01's sessions and reported apart. Its jobs join the
  downloads count. Memory and open-file growth are reported but not scored
  (no documented target).
- Goal: a crash-free day with every download completed.
- Keyboard-alone variant: not applicable (unattended).
