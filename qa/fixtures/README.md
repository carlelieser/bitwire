# QA fixtures

Files and server behaviours the scenarios download from. The QA fixture
server serves them on the host-only network only (A-48); it logs every
request (method, path, `Range`, response status, bytes sent, connection id)
into the run's evidence. Every file is generated from a fixed seed, so its
bytes and SHA-256 are the same on every run; the generator and the server are
in `qa/harness/`.

| Id | Path | Size | Content | Server behaviour |
| --- | --- | --- | --- | --- |
| FX-SMALL | `/files/small.bin` | 1,500,000 B | seed 1 | `200`/`206`, ranges, strong ETag, `Content-Length` |
| FX-LARGE | `/files/large.bin` | 200,000,000 B | seed 2 | as FX-SMALL; paced at 4 MB/s for the file as a whole, across all its connections, so a step can act mid-download |
| FX-CD | `/cd/abc123` | 1,000,000 B | seed 3 | `Content-Disposition: attachment; filename*=UTF-8''report%20%C3%A9t%C3%A9.pdf` |
| FX-404 | `/missing.bin` | — | — | `404 Not Found` |
| FX-500 | `/flaky/large.bin` | 200,000,000 B | seed 2 | once 30 % of the file has been sent, every response still being sent is cut and every new request answers `500`, until the harness switches it off |
| FX-503 | `/busy/small.bin` | 1,500,000 B | seed 1 | as FX-SMALL until the harness arms it (after the add dialog's probe); then its next request answers `503` with `Retry-After: 30`, once |
| FX-BADDIGEST | `/digest/bad.bin` | 1,000,000 B | seed 4 | `Repr-Digest: sha-256=:<digest of other bytes>:` |
| FX-SIDECAR | `/sums/file.iso` + `/sums/file.iso.sha256` | 8,000,000 B | seed 5 | sidecar holds the file's SHA-256 |
| FX-AUTH | `/auth/basic.bin` | 1,000,000 B | seed 6 | as FX-SMALL, but answers `401` with `WWW-Authenticate: Basic realm="QA files"` to any request without the Basic sign-in `qa-user` / `qa-seed-6` (test values, made from the seed) |

Expected SHA-256 of every file is written by the generator into
`qa-runs/<run>/fixtures.sha256` at the start of each run and compared with the
committed table [fixtures.sha256](fixtures.sha256), so a change to a fixture
fails the run's preflight rather than a scenario.

Sizes are decimal. The app shows them in the OS convention (FEATURES §F-5.1
Columns: decimal on macOS, binary on Windows and Linux) with one decimal
(DESIGN §2): FX-SMALL reads "1.5 MB" on macOS and "1.4 MB" on Windows and
Linux.

The server keeps no state between scenarios: the harness resets its log and
every fault before each one.
