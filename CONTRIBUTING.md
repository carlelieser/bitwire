# Contributing

## UI changes

Render a UI change in a browser before opening the pull request: run
`pnpm preview:fake` in `apps/ui`, open the scenario that shows the change, in
light and dark, and say in the PR what you saw. Passing tests do not replace
this. If no scenario can show the change, extend the fake engine under
`apps/ui/src/preview/`. [apps/ui/README.md](apps/ui/README.md) explains the
scenarios.

## Tests

A test must pass or fail the same way on any machine, however slow. So an
assertion follows an event, never a duration:

- Don't sleep to let something happen, and don't poll against a deadline.
  Wait for the event itself: a state commit, a published event, a stream at
  a gate, a line a process prints, its exit.
- Don't read the real clock. Async tests run with
  `#[tokio::test(start_paused = true)]` and give the engine a clock on
  Tokio's time (`PausedClock` in `bw-testkit`). Paused time moves only once
  every task waits, so a timer in a test fires only when nothing else is
  left to happen.
- Bound a wait in paused time, never in real time. The bw-app tests'
  `Watch::until` and `Fixture::wait_for` do this for you.
- A test that drives a real process or a real socket from another thread
  waits on its events with no deadline; CI's timeout ends one that hangs.
- No widened tolerances, retries, or lower-bound-only timing checks.

`cargo xtask check-test-time` fails CI on a real sleep, a read of std's
clocks, or a Tokio timer in a file whose tests run on real time. A place
that reads the clock only as an origin and never waits on it can go on the
allow-list in `xtask/src/test_time.rs`, with its reason.
