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

## Release soak

| Id | Scenario | Criticality |
| --- | --- | --- |
| QA-SOAK-01 | A thousand short sessions | C1 (release gate) |
| QA-SOAK-02 | One day without stopping | C1 (release gate) |
