# The command line

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Teardown: revert the VM
to `qa-base`. Commands run in the guest as a script runs them: off a TTY,
from the home folder, with stdout, stderr and the exit status kept apart.

## QA-CLI-01: Drive downloads and settings from the command line

- Journey: add, list, pause, resume and remove downloads, and change
  settings and the speed limit, from a terminal or a script.
- Criticality: C2. Tier: MVP.
- Documentation (all `docs/FEATURES.md` §F-5.2 unless named):
  - D1 Conventions, Engine unavailable: "With `--no-spawn` and no engine:
    `error: Bitwire engine isn't running.` / `hint: run the command without
    --no-spawn to start it.`, exit `3`"
  - D2 Commands, `add`: "`Added 01HF8Q2K  big.iso  4.4 GiB → ~/iso
    [night]`"; Conventions, Units: "Output uses IEC units"
  - D3 Commands, `add`: "otherwise `--on-duplicate skip|add|replace`,
    default `skip`, printing `Skipped big.iso (already 01HF8Q2K)` with exit
    `0`"
  - D4 Commands, `ls`: "Non-terminal jobs by default; `--all` adds history
    … Columns `ID` (the shortest prefix unique among all jobs, at least 8
    characters, as every printed id is), `NAME`, `SIZE`, `PROGRESS`,
    `SPEED`, `ETA`, `STATE` … No rows: `No downloads.` on stderr, empty
    stdout"
  - D4a Commands, `show <id>`: "Detail pane sections as text: Overview,
    Sources, Connections, Checksums, Request (names only: `(values
    hidden)` for headers, `(hidden)` after a sign-in's scheme), and the
    last 20 log lines; an empty section reads `none`"
  - D5 Commands, `pause`/`resume`: "One line per job: `Paused 01HF8Q2K
    big.iso`"; "`bitwire pause 01HF8...         # ULID or unique prefix`"
  - D6 Conventions, Confirmations: "Off a TTY without `--yes`: `error:
    refusing to {action} without --yes`, exit `2`"
  - D7 Commands, `rm`: "incomplete jobs require `--cancel`, which deletes
    partial data"
  - D8 `bitwire config`: "An unknown key exits `2` with `hint: run
    'bitwire config show' to list the settings.`"
  - D9 Commands, `config`: "Invalid value: `error: invalid value 'x' for
    resume.on_remote_change` / `hint: expected one of restart, fail,
    trust`, exit `2`"
  - D10 "`bitwire config set connections.per_job 12`"; "`config get <key>`
    The value alone"
  - D11 Commands, `limit`: "`limit 5M` sets 5 MB/s; `off` clears";
    §F-5.1 Status bar: "The control reads \"Speed limit: 5 MB/s\" or
    \"Speed limit: Unlimited\" … The control follows `engine.limits`.";
    §F-2.4: the change applies within 1 s
- Preconditions: `qa-base`; neither the app nor the engine running.
- Fixtures: FX-SMALL, FX-LARGE.
- Steps:
  1. `bitwire --no-spawn config show`.
     - Check 1.1 [D1]: exit 3; stderr is exactly the two lines; stdout is
       empty.
  2. `bitwire add <FX-SMALL>`; wait for the job to be Completed (engine),
     bound 30 s. Then `bitwire add <FX-SMALL>` again.
     - Check 2.1 [D2]: exit 0. One line: `Added`, the job's 8-character
       id, `small.bin`, an IEC size, `→` and the folder, with two spaces
       between the fields.
     - Check 2.2 [D3]: exit 0; `Skipped small.bin (already <id>)`; the
       engine lists one job for the link.
     - While `add` is not built (F-5.2's status clause) and `ls` or `show`
       is, FX-SMALL is added in the app instead: open the add dialog with
       Ctrl+N, type the link, press Download, and wait for Completed,
       bound 30 s, so steps 3 have their download.
  3. `bitwire ls`, then `bitwire ls --all`.
     - Check 3.1 [D4]: with only a completed job, `ls` prints nothing on
       stdout and `No downloads.` on stderr.
     - Check 3.2 [D4]: `ls --all` exits 0; its header is `ID NAME SIZE
       PROGRESS SPEED ETA STATE`; a row starts with the job's 8-character
       id and holds `small.bin`.
  3a. `bitwire show <id8>`.
     - Check 3.3 [D4a]: exit 0; stdout holds `small.bin` and a line
       starting with each of Overview, Sources, Connections, Checksums and
       Request.
  4. `bitwire add --paused <FX-LARGE>`; wait for Paused, bound 10 s.
     `bitwire resume <id8>`; wait for the job to leave Paused and Queued,
     bound 10 s. `bitwire pause <id8>`; wait for Paused, bound 5 s.
     - Check 4.1 [D5]: the resume by prefix starts the job; the pause
       prints `Paused <id> large.bin` (the id a prefix of the job's, at
       least 8 characters), exits 0, and the job is Paused.
     - While `add` is not built, FX-LARGE is added in the app (add dialog,
       Download) and waited for Downloading, bound 10 s; then `bitwire
       pause <id8>` (its line and Paused, as above), `bitwire resume
       <id8>`, and `bitwire pause <id8>` again, all scored by check 4.1.
  5. `bitwire rm <id8>`, then `bitwire rm --yes --cancel <id8>`; wait for
     the job to be gone, bound 5 s.
     - Check 5.1 [D6]: the first exits 2 with `error: refusing to … without
       --yes` and the job is still listed.
     - Check 5.2 [D7]: the second exits 0, the job is gone, and no part
       file of `large.bin` is left.
  6. `bitwire config set no.such.key 1`; `bitwire config set
     resume.on_remote_change x`; `bitwire config set connections.per_job
     12`; `bitwire config get connections.per_job`.
     - Check 6.1 [D8]: exit 2 and the hint line on stderr.
     - Check 6.2 [D9]: exit 2 and stderr exactly the two lines.
     - Check 6.3 [D10]: set exits 0; get prints `12` alone.
  7. Start the app; wait for the main window, bound 30 s. `bitwire limit
     5M`, then `bitwire limit off`.
     - Check 7.1 [D11]: the status bar reads `Speed limit: 5 MB/s` within
       1 s of the first, and `Speed limit: Unlimited` within 1 s of the
       second; both exit 0.
- A command F-5.2 lists that the CLI does not have (its `--help` is a
  usage error): while F-5.2's status clause stands ("Of these, `config`,
  `ls`, `show`, `pause`, `resume`, `retry`, `rm`, `mv`, and `limit` are
  built; the others are not yet … refuses them as unrecognized
  subcommands, exit `2`", merged in #225 and widened in #249 and #378), its step's
  checks score NOT BUILT when the CLI refuses it with exit 2, and FAIL at
  S2 when it refuses it any other way (P-42). While `add` is missing,
  `ls` and `show` read a download the app adds (step 2), and the job
  commands act on one the app adds (step 4).
- Goal: every check met, a NOT BUILT check aside (P-42).
- Keyboard-alone variant: not applicable (C2, no window but step 7).
- Not here: the CLI side of the P-38 torrent gate (`bitwire add` with a
  magnet). P-42 keeps it out of the torrent gate scenario while `add` is
  not built; the PR that builds `add` brings the P-38 behaviour, and the
  check is added then.
