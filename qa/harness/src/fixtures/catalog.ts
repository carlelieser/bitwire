/** What the fixture server does for one path (qa/fixtures/README.md). */
export type Behaviour =
  | { kind: "file" }
  | { kind: "paced"; bytesPerSecond: number }
  | { kind: "notFound" }
  | { kind: "failWhenSwitched" }
  | { kind: "busyOnce"; retryAfterSeconds: number }
  | { kind: "wrongDigest"; wrongSeed: number }
  | { kind: "disposition"; filename: string }
  | { kind: "basicAuth"; realm: string; userName: string; password: string };

export type Fixture = {
  id: string;
  path: string;
  seed: number;
  size: number;
  behaviour: Behaviour;
};

/** The fixture table; ids and sizes match qa/fixtures/README.md. */
export const FIXTURES: readonly Fixture[] = [
  { id: "FX-SMALL", path: "/files/small.bin", seed: 1, size: 1_500_000, behaviour: { kind: "file" } },
  // 1 KiB, for scenarios that need many downloads at once (QA-LSU-02 adds 1,001 of it, told apart by a query).
  { id: "FX-TINY", path: "/files/tiny.bin", seed: 9, size: 1_024, behaviour: { kind: "file" } },
  {
    id: "FX-LARGE",
    path: "/files/large.bin",
    seed: 2,
    size: 200_000_000,
    behaviour: { kind: "paced", bytesPerSecond: 4_000_000 },
  },
  {
    id: "FX-CD",
    path: "/cd/abc123",
    seed: 3,
    size: 1_000_000,
    behaviour: { kind: "disposition", filename: "report été.pdf" },
  },
  { id: "FX-404", path: "/missing.bin", seed: 0, size: 0, behaviour: { kind: "notFound" } },
  { id: "FX-500", path: "/flaky/large.bin", seed: 2, size: 200_000_000, behaviour: { kind: "failWhenSwitched" } },
  {
    id: "FX-503",
    path: "/busy/small.bin",
    seed: 1,
    size: 1_500_000,
    behaviour: { kind: "busyOnce", retryAfterSeconds: 30 },
  },
  {
    id: "FX-BADDIGEST",
    path: "/digest/bad.bin",
    seed: 4,
    size: 1_000_000,
    behaviour: { kind: "wrongDigest", wrongSeed: 40 },
  },
  { id: "FX-SIDECAR", path: "/sums/file.iso", seed: 5, size: 8_000_000, behaviour: { kind: "file" } },
  {
    id: "FX-AUTH",
    path: "/auth/basic.bin",
    seed: 6,
    size: 1_000_000,
    // A test sign-in, made from the seed: the fixture server is host-only and guards nothing.
    behaviour: { kind: "basicAuth", realm: "QA files", userName: "qa-user", password: `qa-seed-${6}` },
  },
];

export function fixtureById(id: string): Fixture {
  const fixture = FIXTURES.find((candidate) => candidate.id === id);
  if (!fixture) throw new Error(`unknown fixture ${id}`);
  return fixture;
}
