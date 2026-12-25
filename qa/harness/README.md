# QA harness

Runs the scenarios in [../scenarios](../scenarios) against the real app and the
real engine in a VM, and writes a scored report (criteria in
[../criteria.md](../criteria.md); method in ADR-0014).

## How it drives the app

| What | How |
| --- | --- |
| Keyboard, pointer on the desktop | Real input events through the hypervisor (QEMU QMP `input-send-event`) |
| Reading the window, clicking an element | WebDriver: `tauri-driver` in the guest, reached through an SSH forward |
| The engine's own view (evidence and waits only) | [guest/rpc.py](guest/rpc.py), read-only methods |
| Downloads | The fixture server on the host, reached by the guest at `10.0.2.100:8080` only (QEMU `restrict=on`, `guestfwd`) |
| Screenshots | The guest framebuffer (QMP `screendump`) and the window (WebDriver) |
| The welcome flow at a launch (a new data folder shows it since #387) | A scenario's launch leaves it by **Skip setup**, a WebDriver click, and waits for the main window; if that does not come the scenario's checks are BLOCKED. A launch that shows no flow goes straight on. A scenario about the flow sets `isAboutWelcome` and gets the flow as the app shows it. The report's header names the scenarios whose launch skipped it, and any whose launch showed none of the flow, the main window or Start failed within 30 s |
| While the guest's network link is down (QA-NET-01) | The QEMU guest agent on virtio-serial: engine reads, and WebDriver calls sent to `tauri-driver` from inside the guest |

Every step waits on a stated condition with a bound; nothing is retried. A
step that fails blocks the checks after it, naming the step.

## Running

The harness is its own pnpm project with its own lockfile
([pnpm-workspace.yaml](pnpm-workspace.yaml)), apart from the product workspace
at the repository root. Install and run it from this folder:

```bash
pnpm install
```

```bash
pnpm qa --config <harness.json> --build <dir with bitwire-desktop, bitwired, bitwire> --os "<guest OS>"
```

`pnpm check` type-checks it and `pnpm test` runs its tests.

`--only <scenario id>` runs one scenario (repeatable). The config file names
the VM folder, its start script and snapshot, the SSH and WebDriver ports, the
guest user and key, and where runs go; see [src/config.ts](src/config.ts).
Evidence goes to `<runsDir>/<date>-<platform>-<commit>/`, outside git.

## One guest at a time, gated on the host's CPU and memory (A-99, A-107, A-112)

A-107 suspends A-99's second guest. Every run waits up to 2 h to take
`bitwire-qa/vm.lock` (made with mkdir, with an `owner` file) and for any
other QA guest's run to end; a running guest leaves a marker named after
its VM folder in `bitwire-qa/vm-run/` (a marker whose process is gone is
ignored). A run refuses to start below 40 GB free (A-51).

A-112 replaces the load-average gate, which misreads on macOS. Each guest
start waits, up to 2 h, until the host's CPU in use is at most 50 % (100 −
idle on the second "CPU usage" line of `top -l 2 -s 5 -n 0`) and
`memory_pressure` reports at least 10 % free; `start.sh` gives the guest 4
vCPUs and 8 GB. While the guest runs the CPU is sampled each minute, and
after 5 minutes above 90 % the guest is stopped (the scenario's remaining
checks are then BLOCKED). Each start, held start, overload stop and stop is
logged with the CPU and memory figures in the run's `host-load.log`. Every
report says which guest ran beside it, or "alone". A build in a guest
takes `vm.lock` by hand, starts under the same CPU and memory rule, and
logs the figures at start and stop.

## Release soak

The release soak ([../soak.md](../soak.md)) runs from the same command:

```bash
pnpm qa --config <harness.json> --build <dir> --os "<guest OS>" --soak short --sessions 1000 --tier v0.1
```

```bash
pnpm qa --config <harness.json> --build <dir> --os "<guest OS>" --soak long --hours 24 --tier v0.1
```

- `--soak short` is QA-SOAK-01. It prepares the VM once, then runs the
  sessions in a row; each session's record is appended to
  `QA-SOAK-01/sessions.jsonl` as it ends.
- `--soak long` is QA-SOAK-02. It writes its tasks and 5-minute samples to
  `QA-SOAK-02/samples.jsonl`. Under 24 hours, the network cut comes at half
  time.
- Both write `summary.md`: the counts, the percentages and the verdict against
  the tier's SPEC §8 targets, and every session that was not crash-free, hung
  or left an OS crash record.

## Linux VM

[vm/linux/start.sh](vm/linux/start.sh) boots the guest (QEMU, HVF, virtio-gpu
1440 × 900, USB keyboard and tablet). [vm/linux/user-data.template](vm/linux/user-data.template)
provisions an Ubuntu cloud image with GNOME, autologin, WebKitWebDriver, the
QEMU guest agent, the build tools, and the harness's SSH key; `tauri-driver` is installed afterwards
under the build slot, then the VM is snapshotted as `qa-base`.

Known limits: the tray menu is activated through `com.canonical.dbusmenu`
where GNOME's indicator does not open it for the harness's pointer, and the
first window's documented size cannot be observed at 1440 × 900 (GNOME
maximizes it). Both are stated in each report that meets them.
