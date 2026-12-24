# QA scoring criteria

Every QA scenario run is scored by this document, so runs are comparable over
time and across platforms. QA audits `main`: it runs the built app with its
real engine and reports what it finds. It does not gate pull requests.

Decided by the product owner as P-21 (verdicts, severity, what evidence must
show). The mechanism (VMs, framebuffer capture, WebDriver, networks) is
ADR-0014, from architecture decisions A-48 and A-50.

## 1. What a scenario is

A critical user scenario is one thing a person does with Bitwire, end to end,
in the real app window with the real engine, written as a fixed procedure.
Every expected outcome is traced to an exact documentation sentence (file,
section, quoted sentence). A scenario has numbered **checks**; each check is
one observable outcome. The browser preview with the fake engine is never
evidence.

## 2. Verdict per check

| Verdict | Meaning |
| --- | --- |
| PASS | The observed outcome is the documented one, with its evidence attached. A string the docs give is compared as text, exactly. |
| FAIL | The observed outcome differs from the documented one; or the app crashed, hung past the step's bound, lost or altered data, sent traffic the person's jobs do not need, or showed an error the docs do not call for. A behaviour main's docs state as current for a tier already reached is a FAIL when it is missing, never NOT BUILT. |
| BLOCKED | The check could not be done, because an earlier step failed (named) or the environment failed (named, recorded as an environment fault, never a product defect). Never counted as a pass. |
| NOT BUILT | Main itself says the behaviour is pending: its tier is later than the current one, a TODO line names it, or the docs mark the sentence as arriving with a named PR. Listed, not scored. |
| UNCLEAR | The docs are ambiguous, contradict themselves or another document, or are silent where the app does something a person would find wrong. Sent with the exact sentence (or "silent") and the observation to the product owner (behaviour) or the architect (mechanism). Not scored until ruled. |

## 3. Verdict per scenario run

The first that applies is the verdict:

1. BLOCKED: no check could be evaluated, or the environment failed.
2. NOT BUILT: every check is NOT BUILT.
3. FAIL: any S1 defect occurred, or the scenario's goal was not reached.
4. PARTIAL: the goal was reached, and at least one check FAILED.
5. PASS: the goal was reached, and every check evaluated PASSED.

A run with an UNCLEAR check carries its verdict as provisional until every one
is ruled. Score per run = PASS checks / (checks − NOT BUILT − UNCLEAR);
BLOCKED checks count against it.

A scenario passes or fails on its first run. Nothing is retried until it
passes, and a scenario is never weakened to make it pass: a change to a
scenario is a reviewed commit that states its reason.

## 4. Severity

| Severity | Definition |
| --- | --- |
| S1 Critical | Data lost or corrupted (wrong bytes delivered as complete, a file overwritten, moved, or deleted unasked); the person handed something wrong as if right (a cut or wrong link copied as whole, Verified shown for a file that was not, a confirmation whose safe choice removes things); a crash or a hang that needs a kill; a security or privacy breach, including traffic G7 forbids; or a C1 journey that cannot be completed at all. |
| S2 Major | A documented behaviour of a C1 or C2 journey is wrong or missing with no reasonable workaround; a C1 journey that cannot be done by keyboard alone or with a screen reader; wording that leads the person to a wrong or destructive choice. |
| S3 Minor | A documented behaviour wrong with a reasonable workaround, or wrong in a C3 journey; wording that misstates what happened or what to do, or differs from the docs' string. |
| S4 Cosmetic | A visual or layout departure from DESIGN that changes no behaviour and no meaning. |

QA rates each finding from this table. The product owner may re-rate any
finding for its effect on the person, and the architect where the rating
turns on a technical fact (whether data could leak or be corrupted). A
re-rating is written into the finding with its reason and who made it, and
the engineering lead is told.

## 5. Criticality

- **C1**: a journey without which Bitwire fails its purpose: adding a download
  and getting the right file, pausing, resuming, and retrying, surviving a
  restart, sleep, or a lost network, verifying a file, and removing downloads
  safely.
- **C2**: a journey most people use: queues, categories, schedules, the
  browser extension, settings, BitTorrent.
- **C3**: advanced or rare: plugins, CLI options, unusual recoveries.

Every C1 scenario is also run once per platform by keyboard alone.

## 6. Evidence a run must carry

A run without this evidence is not a run.

- Build identity: `main` commit, build profile and features, platform, OS
  version, VM snapshot id, harness version, and the scenario file's commit.
- Per step: a framebuffer screenshot of the guest taken by the hypervisor,
  showing the real window, before and after each action, named by step.
- For every check on wording, the text as the app exposes it (accessibility
  tree or DOM text), beside the screenshot.
- For a check on a DESIGN rule, light and dark themes, and keyboard focus
  where the rule concerns it.
- The shell log and the engine (`bitwired`) log for the run, and the engine
  database copied at the end.
- The fixture server's request log when the scenario downloads.
- For file outcomes: path, size, and SHA-256 of each produced file, compared
  with the expected value.
- For a check on privacy (G7) or on where Bitwire connects, a capture of
  every connection the run made, compared against the connections the
  scenario expects. A scenario tagged `network: internet` records when its
  internet interface was up.
- Fixtures and test accounts only: no evidence holds a real person's data,
  credentials, or links; any secret a fixture needs is redacted from logs
  before they are kept.
- Each FAIL links a defect with: steps to reproduce, expected (the doc
  sentence quoted), observed, evidence paths, severity.

Run evidence is kept outside git, in `qa-runs/<date>-<platform>-<main sha>/`
(A-48). Every report states that only arm64 builds are exercised (A-48 Q5).

## 7. Coverage

[coverage.md](coverage.md) has one row per documented behaviour: doc
reference, tier, on main, scenario ids, the last verdict per platform, and
defect ids. A behaviour with no scenario is listed as UNTESTED, never omitted.
