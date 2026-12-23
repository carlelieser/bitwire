# QA-<AREA>-<nn>: <title>

- Journey: <what the person is trying to get done, one sentence>
- Criticality: C1 | C2 | C3 ([criteria §5](../criteria.md#5-criticality))
- Tier: MVP | v0.2 | v0.3 | … (the tier of the behaviour it checks; decides NOT BUILT)
- Platforms: macOS, Windows, Linux
- Network: host-only | internet
- Documentation (one line per traced claim, quoted exactly):
  - D1 `docs/FEATURES.md` §<section>: "<sentence>"
- Preconditions: <VM snapshot; app state; settings>
- Fixtures: <ids from [fixtures](../fixtures/README.md), with server behaviour>
- Steps (each waits on a stated condition with a bound, never a fixed time):
  1. <action> — wait: <condition>, bound <n s>
     - Check 1.1 [D1]: <expected outcome, observable>
- Goal: <the outcome that decides FAIL vs PARTIAL>
- Keyboard-alone variant (C1 only): <which steps change, and the keys>
- Teardown: revert the VM to its snapshot.
- Not built: <checks depending on work main marks pending, with the TODO line or tier>
