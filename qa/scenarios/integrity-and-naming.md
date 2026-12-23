# Verifying files and naming them safely

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platforms macOS, Windows, Linux; Network host-only; Preconditions as in
[add.md](add.md); Teardown: revert the VM to `qa-base`.

## QA-INT-01: A checksum the person types

- Journey: give the checksum a site publishes and be told whether the file matches.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-4.1: "Status shown in list: unverified / verified / mismatch, in the job list's Checksum column"
  - D2 `FEATURES.md` §F-5.1 Add dialog, messages, Checksum recognized: "Algorithm name, e.g. \"SHA-256\""
  - D3 `FEATURES.md` §F-4.2: "Files appear at their final name only when complete and verified."
- Fixtures: FX-SMALL.
- Steps:
  1. Open the add dialog, type the FX-SMALL URL, type its true SHA-256 (`sha256:` prefix) in the Checksum field — wait: field message shown, bound 2 s.
     - Check 1.1 [D2]: the message under the field reads "SHA-256".
  2. **Download** — wait: Completed, bound 30 s.
     - Check 2.1 [D1]: the Checksum column reads "Verified" (case as the column shows it, compared with the UI's documented label; UNCLEAR if the docs give only the lowercase form).
  3. Add FX-SMALL again with **Add again** and a wrong SHA-256 (the true one with its last digit changed) — wait: state Failed, bound 30 s.
     - Check 3.1 [D1]: the Checksum column reads "Mismatch"; the failure reason names a checksum mismatch.
     - Check 3.2 [D3]: no file for this job exists at its final name (the first job's file is untouched, SHA-256 unchanged).
- Goal: the right file is verified, and the wrong checksum never produces a file at the final name.
- Keyboard-alone variant: type into the checksum field by `Tab`; read the column through the row's accessible name.

## QA-INT-02: A server that sends a wrong digest

- Journey: a server describes its file wrongly; Bitwire refuses to hand over bad bytes.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-4.1 Accept: "a server sending a wrong `Repr-Digest` yields a job `Failed` with `checksum_mismatch` after one automatic restart, the part file is kept for inspection, and nothing appears at the final path."
- Fixtures: FX-BADDIGEST.
- Steps:
  1. Add FX-BADDIGEST — wait: state Failed, bound 60 s.
     - Check 1.1 [D1]: the server log shows the file fetched twice from byte 0 (one automatic restart), then nothing.
     - Check 1.2 [D1]: the failure is `checksum_mismatch` (detail pane / `job.get` in the evidence).
     - Check 1.3 [D1]: the part file exists; nothing exists at the final path.
- Goal: no file at the final path.

## QA-INT-03: A published checksum next to the file

- Journey: the site publishes `file.iso.sha256`; Bitwire offers it and verifies with it.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-4.1 Sidecar files: "The add dialog offers what it finds with **Use published checksum**; the filled field reads \"SHA-256 from {sidecar file}\""
  - D2 `FEATURES.md` §F-4.1 Sidecar files: "While `checksum.sidecar_discovery` is on, probing a link looks for `{url}.sha256`"
- Fixtures: FX-SIDECAR.
- Preconditions add: Settings → Downloads **Look for published checksums** turned on.
- Steps:
  1. Open the add dialog, type the FX-SIDECAR URL — wait: **Use published checksum** visible, bound 5 s.
  2. Choose it.
     - Check 2.1 [D1]: the field reads exactly "SHA-256 from file.iso.sha256" (or the sidecar's URL, as the front end documents `{sidecar file}`; UNCLEAR if neither).
  3. **Download** — wait: Completed, bound 30 s.
     - Check 3.1: the Checksum column reads "Verified"; the server log shows exactly one request for `file.iso.sha256`.
- Goal: the file is verified against the published checksum.

## QA-FIN-01: Saving next to a file with the same name

- Journey: download a file whose name is already taken in the folder, and keep both.
- Criticality: C1. Tier: MVP.
- Documentation:
  - D1 `FEATURES.md` §F-4.2: "Conflict policy when the name exists: rename (`name (1).ext`, default), overwrite, skip, fail."
  - D2 `FEATURES.md` §F-5.1 Add dialog, messages, Name clash under Rename: "\"Will save as {new name}\""
  - D3 `FEATURES.md` §F-4.2 Accept: "no file exists at the final path at any point before verification"
- Fixtures: FX-LARGE.
- Preconditions add: a file `large.bin` (100 bytes of known content) placed in the download folder.
- Steps:
  1. Open the add dialog with the FX-LARGE URL — wait: the row's name line, bound 5 s.
     - Check 1.1 [D2]: it reads "Will save as large (1).bin".
  2. **Download**; while it runs, poll the folder listing on every engine progress event — wait: Completed, bound 120 s.
     - Check 2.1 [D3]: `large (1).bin` never appears before the job's state is Completed (or Verifying ends).
     - Check 2.2 [D1]: `large (1).bin` has the fixture's SHA-256; `large.bin` still holds its 100 bytes.
- Goal: both files exist, neither damaged.
