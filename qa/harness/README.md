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
