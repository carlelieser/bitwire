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
| FX-LARGE | `/files/large.bin` | 200,000,000 B | seed 2 | as FX-SMALL; paced at 4 MB/s per connection so a step can act mid-download |
| FX-CD | `/cd/abc123` | 1,000,000 B | seed 3 | `Content-Disposition: attachment; filename*=UTF-8''report%20%C3%A9t%C3%A9.pdf` |
| FX-404 | `/missing.bin` | — | — | `404 Not Found` |
| FX-500 | `/flaky/large.bin` | 200,000,000 B | seed 2 | first N requests after a switch answer `500`; switch set by the harness |
| FX-503 | `/busy/small.bin` | 1,500,000 B | seed 1 | first request `503` with `Retry-After: 30`, then as FX-SMALL |
| FX-BADDIGEST | `/digest/bad.bin` | 1,000,000 B | seed 4 | `Repr-Digest: sha-256=:<digest of other bytes>:` |
| FX-SIDECAR | `/sums/file.iso` + `/sums/file.iso.sha256` | 8,000,000 B | seed 5 | sidecar holds the file's SHA-256 |

Expected SHA-256 of every file is written by the generator into
`qa-runs/<run>/fixtures.sha256` at the start of each run and compared with the
generator's committed table, so a change to a fixture fails the run's
preflight rather than a scenario.

Sizes are decimal so each has one documented display form (DESIGN §2: one decimal; FEATURES F-2.4: decimal units): FX-SMALL reads "1.5 MB".
