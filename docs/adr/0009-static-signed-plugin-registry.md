# ADR-0009: Plugin registry is a Git-reviewed, signed static index on a CDN

- Status: Accepted

## Context

FR-X3 requires a plugin registry with signed packages, versioning, and update
checks. It ships in v0.3. Plugin authors need easy distribution; users need
to know a package is the one that was reviewed.

The roadmap rates plugin ecosystem abuse (malware, piracy tools) as a
high-impact risk. G7 requires registry checks to carry no identifiers and to
be possible to disable. Organizations need private registries and mirrors.

A registry that runs as a service would be one more system to operate and
secure.

## Decision

- The registry is a static file layout served from a CDN:
  - `index.json`: `serial`, `expires`, plugin summaries, digests of every
    per-plugin file, and the blocklist.
  - `index.json.minisig`: an Ed25519 signature by the registry key.
  - `plugins/<id>.json`: versions, digests, capabilities, publisher identity,
    and yanked flags.
  - `blobs/sha256/<digest>.bwx`: immutable packages.
- Publishing is a pull request against the index repository.
  `bitwire-plugin publish` signs the package and opens it. Registry CI
  validates the manifest, runs the conformance suite, checks imports against
  declared capabilities, and applies the review policy. On merge the package
  is copied to `blobs/` and the index is regenerated and signed.
- Packages are signed with Sigstore keyless signing, tied to the publisher's
  OIDC identity. The first release binds a plugin id to that identity.
- The engine verifies everything offline after download: the index signature
  against embedded registry keys, `serial` not lower than the last seen,
  `expires` in the future, the blob digest, and the Sigstore bundle.
- Mirrors and private registries are copies of the same layout, signed with
  their own key (`plugins.registry_url`, `plugins.registry_keys`).
- Sideloading stays possible with an "unverified" warning, and managed policy
  can turn it off.

## Consequences

Positive:

- Every change to the registry has an auditable Git history and review.
- There is no registry service to run or secure.
- Mirrors are plain file copies.
- `serial` and `expires` defeat rollback and freeze attacks.
- The blocklist travels in the signed index.

Negative / costs:

- Every publish goes through a pull request, CI, and review before it is
  visible.
- A blocklisted plugin is disabled on the next index refresh, not instantly.
- Registry and Sigstore trust roots are embedded in the engine. The engine
  carries the current and next registry key.

## Alternatives considered

- **An OCI registry.** Rejected: it adds a client and an operated service for
  no benefit at this scale.
- **An operated registry service.** Ruled out by the rationale: the decision
  is to have no service to run or secure.

## References

- [ARCHITECTURE §12.4 Configuration](../ARCHITECTURE.md#124-configuration)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §2.1 Goals](../SPEC.md#21-goals)
- [SPEC §10 Decisions (D3)](../SPEC.md#10-decisions)
- [PLUGINS §9.1 Registry](../PLUGINS.md#91-registry)
- [PLUGINS §9.2 Sideloading](../PLUGINS.md#92-sideloading)
- [FEATURES F-6.3 Plugin registry](../FEATURES.md#f-63-plugin-registry--v03--fr-x3)
- [ROADMAP v0.3](../ROADMAP.md#v03--protocols-and-plugin-registry)
- [ROADMAP risks](../ROADMAP.md#risks)
