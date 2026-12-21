# Bitwire UI

SolidJS front end shared by the desktop app (Tauri) and the web UI. Commands run
in this folder.

| Command | What it does |
| --- | --- |
| `pnpm dev` | Vite dev server on port 1420, for the desktop shell |
| `pnpm check` | Type-check, including the preview |
| `pnpm test` | Unit tests |
| `pnpm build` | Type-check and production build into `dist/` |
| `pnpm preview:fake` | Browser preview over a fake engine, on port 1421 or the next free one |
| `pnpm gen:rpc` | Regenerate `src/engine/rpc.gen.ts` from `api/bitwire-rpc.json` |

## Rendering UI in a browser

A UI change is rendered with the preview before its pull request, and the PR
says what was seen. Reading the code or running the unit tests does not count.

```sh
pnpm preview:fake
```

Open `http://localhost:1421/preview.html` (the port Vite prints). With no
window chosen the page lists every scenario with links. A link is an address
with these query parameters:

| Parameter | Values | Default |
| --- | --- | --- |
| `window` | `main`, `settings` | the list of scenarios |
| `scenario` | see below | `all` |
| `theme` | `light`, `dark`, `system` | `light` |
| `density` | `comfortable`, `compact` | `comfortable` |
| `view` | a sidebar view key: `all`, `state:waiting`, `queue:q-work` | `all` |
| `add` | `1` opens the add dialog | off |

Example: `/preview.html?window=main&scenario=low-space&theme=dark&view=state:waiting&add=1`.

Every load starts from empty browser storage, so an address always shows the same
thing. The add dialog is probed with fake links: a link containing `big` is
4.7 GB, `huge` 40 GB, `small` 3 MB, `unknown-size` has no size, `broken` fails.

Scenarios (`src/preview/scenario.ts`):

| Scenario | Shows |
| --- | --- |
| `all` | A job in every state, pause reason, and failure kind; each disk-full message; running jobs with and without a connection target and host limit; every connection status; four queues, one paused; settings from every layer, including environment and `--set`; a left-over `config.toml`; 200 GB free |
| `integrity` | Checksums in every state on the Integrity tab: unverified, verifying 63% (held there), verified from two origins, mismatch on a failed job, an unsupported plugin algorithm, weak MD5 and SHA-1, and none; two running downloads go on to verify, one matching and one not |
| `empty` | First run: no downloads, none ever added |
| `empty-cleared` | No downloads left after a cleared history |
| `low-space` | 2 GB free, for the add dialog's warning |
| `space-unreadable` | The engine cannot read the free space |
| `engine-stops` | The engine goes away after 3 s and stays away |
| `engine-reconnects` | The engine goes away after 3 s and answers the second reconnect |
| `start-failed`, `start-failed-config` | The engine does not start; the second adds the default-settings action |

Checksums: the add dialog's Name and Checksum fields and the editor's Checksum
field work against the fake engine, which refuses a text the real engine would
refuse. In the add dialog, `d41d8cd98f00b204e9800998ecf8427e` reads as a
recognized MD5 and `abc` as malformed. A download with a
checksum in an algorithm the fake engine has is hashed for 5 s after it
downloads (reporting `verifiedBytes`) and then completes, unless its digest
ends in `dead`, which never matches: the job fails with `checksum_mismatch`
and shows the computed digest. A checksum in any other algorithm, such as
`xxh3:2d06800538d394c2`, is shown as unsupported and not enforced.

Progress and state changes arrive on a timer: downloads advance and finish, and
two waiting jobs retry when their time comes, run for 8 s, and wait again. The
fake engine answers every RPC method, and changes it is asked for (pause, move,
queue and settings edits, adds) persist until the page reloads. The settings
window opens in its own tab with its own engine, so the two do not share state.
Shell calls that would leave the page (reveal, open, update) are recorded in
`bitwirePreview.shellCalls` in the console.

### How it stays in step and out of the build

`src/preview/engine.ts` implements every method of the generated `EngineApi`,
and its defaults are typed against `SettingsView`, so a schema change that adds
or changes a method or setting fails `pnpm check` until the fake is updated. The
fake shell implements `Shell`.

`preview.html` is a second HTML entry. `vite build` builds only `index.html`,
so nothing under `src/preview/` reaches `dist/`; CI fails the build if the string
`bitwire-preview` appears there. Check locally with
`pnpm build && ! grep -r bitwire-preview dist`.
