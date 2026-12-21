# Contributing

## UI changes

Render a UI change in a browser before opening the pull request: run
`pnpm preview:fake` in `apps/ui`, open the scenario that shows the change, in
light and dark, and say in the PR what you saw. Passing tests do not replace
this. If no scenario can show the change, extend the fake engine under
`apps/ui/src/preview/`. [apps/ui/README.md](apps/ui/README.md) explains the
scenarios.
